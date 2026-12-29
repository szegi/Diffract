//! Comparing arrays whose order counts.

use std::collections::{HashMap, HashSet};

use super::hash::IGNORED;
use super::similar::{ids, ids_allow, same_keys, Sig, ALIKE, ALL_PAIRS};
use super::walk::Walk;
use super::PatchOp;
use crate::json::{raw_json, Node, Value};
use crate::path::Seg;
use crate::seqdiff::Op;

/// An array item reported as removed or added.
#[derive(Clone, Copy)]
pub(super) struct Reported {
    /// Index of the change that reports it.
    pub(super) change: usize,
    /// Index of the item in its own array.
    pub(super) item: usize,
}

/// Both versions of an array while they are compared.
pub(super) struct Arrays<'a> {
    pub(super) left: &'a [Node],
    pub(super) right: &'a [Node],
    pub(super) left_hashes: Vec<u64>,
    pub(super) right_hashes: Vec<u64>,
    /// With a number tolerance: hashes that leave numbers out, so that equal
    /// items always have the same one.
    pub(super) loose_hashes: Option<(Vec<u64>, Vec<u64>)>,
    pub(super) removed: Vec<Reported>,
    pub(super) added: Vec<Reported>,
    /// Position in the array as the patch is applied.
    patched: usize,
    /// The hashes as sets, once they are needed.
    hash_sets: Option<(HashSet<u64>, HashSet<u64>)>,
}

impl Arrays<'_> {
    /// Neither item `i` nor item `j` occurs anywhere on the other side.
    fn both_unique(&mut self, i: usize, j: usize) -> bool {
        let (left, right) = self.hash_sets.get_or_insert_with(|| {
            let set = |v: &[u64]| v.iter().copied().collect();
            (set(&self.left_hashes), set(&self.right_hashes))
        });
        !right.contains(&self.left_hashes[i]) && !left.contains(&self.right_hashes[j])
    }
}

/// Finds which inserted item a deleted one turned into: scalars pair with
/// scalars and arrays with arrays, in order. Objects have to share an
/// identifier or half of their properties.
struct Successors {
    left_sigs: Vec<Option<Sig>>,
    right_sigs: Vec<Option<Sig>>,
    left_ids: HashSet<u64>,
    right_ids: HashSet<u64>,
    by_id: HashMap<u64, Vec<usize>>,
    /// For every position, the first scalar and the first array from there on.
    next_scalar: Vec<Option<usize>>,
    next_array: Vec<Option<usize>>,
    /// How many insertions are looked at for each deleted object.
    window: usize,
    /// One object replaced another with the same properties.
    replaced: bool,
}

impl Successors {
    fn new(left_sigs: Vec<Option<Sig>>, right_sigs: Vec<Option<Sig>>, inserted: &[&Node]) -> Self {
        let mut by_id: HashMap<u64, Vec<usize>> = HashMap::new();
        for (q, sig) in right_sigs.iter().enumerate() {
            if let Some(id) = sig.as_ref().and_then(|s| s.id) {
                by_id.entry(id).or_default().push(q);
            }
        }
        let mut next_scalar = vec![None; inserted.len() + 1];
        let mut next_array = next_scalar.clone();
        for (q, item) in inserted.iter().enumerate().rev() {
            next_scalar[q] = next_scalar[q + 1];
            next_array[q] = next_array[q + 1];
            match item.value {
                Value::Object(_) => {}
                Value::Array(_) => next_array[q] = Some(q),
                _ => next_scalar[q] = Some(q),
            }
        }
        let all_pairs = left_sigs.len() * right_sigs.len() <= ALL_PAIRS;
        Successors {
            left_ids: ids(left_sigs.iter().flatten()),
            right_ids: ids(right_sigs.iter().flatten()),
            by_id,
            next_scalar,
            next_array,
            window: if all_pairs { usize::MAX } else { 64 },
            replaced: false,
            left_sigs,
            right_sigs,
        }
    }

    /// The insertion, from position `from` on, that deletion `p` pairs with.
    fn find(&self, p: usize, deleted: &Node, from: usize) -> Option<usize> {
        match (&deleted.value, &self.left_sigs[p]) {
            (Value::Object(_), Some(sig)) => self.find_object(sig, from),
            (Value::Array(_), _) => self.next_array[from],
            _ => self.next_scalar[from],
        }
    }

    fn find_object(&self, sig: &Sig, from: usize) -> Option<usize> {
        let end = self.right_sigs.len().min(from.saturating_add(self.window));
        let alike = |q: &usize| {
            self.right_sigs[*q].as_ref().is_some_and(|other| {
                ids_allow(sig, other, &self.left_ids, &self.right_ids) && sig.score(other) >= ALIKE
            })
        };
        if let Some(q) = (from..end).find(alike) {
            return Some(q);
        }
        if self.replaced {
            return Some(0);
        }
        let same_id = self.by_id.get(&sig.id?)?;
        let next = same_id.partition_point(|&q| q < from);
        same_id.get(next).copied()
    }
}

/// The run of deletions and insertions that starts at `ops[*k]`.
pub(super) fn next_block(ops: &[Op], k: &mut usize) -> (Vec<usize>, Vec<usize>) {
    let (mut deleted, mut inserted) = (Vec::new(), Vec::new());
    while let Some(op) = ops.get(*k) {
        match op {
            Op::Delete(i) => deleted.push(*i),
            Op::Insert(j) => inserted.push(*j),
            Op::Equal(..) => break,
        }
        *k += 1;
    }
    (deleted, inserted)
}

impl<'a, 'o> Walk<'a, 'o> {
    pub(super) fn array(&mut self, la: &'a [Node], ra: &'a [Node]) {
        if self.lpath != self.rpath {
            let objects = |v: &[Node]| v.iter().any(|n| matches!(n.value, Value::Object(_)));
            // An empty one may be the other half of a list of objects.
            if objects(la) || objects(ra) || la.is_empty() || ra.is_empty() {
                let (from, to) = (self.lpath.clone(), self.rpath.clone());
                self.array_paths.insert(from, to);
            }
        }
        if let Some(rec) = &mut self.record {
            if rec.path == self.lpath {
                rec.right_path = Some(self.rpath.clone());
            }
        }
        if self.cmp.unordered(la, ra) {
            self.array_unordered(la, ra);
        } else {
            self.array_ordered(la, ra);
        }
    }

    /// Hashes that are the same for items that are equal under the options.
    pub(super) fn hashes(&self, items: &'a [Node], segs: &[Seg<'a>]) -> Vec<u64> {
        self.hashes_with(items, segs, !self.cmp.has_tolerance())
    }

    fn hashes_with(&self, items: &'a [Node], segs: &[Seg<'a>], exact: bool) -> Vec<u64> {
        let mut s = segs.to_vec();
        items
            .iter()
            .enumerate()
            .map(|(i, n)| {
                s.push(Seg::Index(i));
                let h = if !self.cmp.ign.is_empty() && self.cmp.ignored(&s) {
                    // Ignored items compare equal to anything at the same spot.
                    IGNORED
                } else {
                    self.cmp.hash_with(n, &mut s, exact)
                };
                s.pop();
                h
            })
            .collect()
    }

    fn array_ordered(&mut self, left: &'a [Node], right: &'a [Node]) {
        let mut arrays = Arrays {
            left_hashes: self.hashes_with(left, &self.ls, true),
            right_hashes: self.hashes_with(right, &self.rs, true),
            loose_hashes: self
                .cmp
                .has_tolerance()
                .then(|| (self.hashes(left, &self.ls), self.hashes(right, &self.rs))),
            left,
            right,
            removed: Vec::new(),
            added: Vec::new(),
            patched: 0,
            hash_sets: None,
        };
        let first_change = self.changes.len();
        let ops = self.align(&arrays);
        let mut k = 0;
        while k < ops.len() {
            if let Op::Equal(i, j) = ops[k] {
                self.pair(left, right, i, j, arrays.patched);
                arrays.patched += 1;
                k += 1;
            } else {
                let (deleted, inserted) = next_block(&ops, &mut k);
                self.edited_block(&mut arrays, &deleted, &inserted);
            }
        }
        if self.cmp.o.detect_moves && !arrays.removed.is_empty() && !arrays.added.is_empty() {
            self.find_moves(&arrays, first_change);
        }
    }

    /// Pair deleted and inserted items in order when they look alike; the
    /// rest is removed or added.
    fn edited_block(&mut self, arrays: &mut Arrays<'a>, deleted: &[usize], inserted: &[usize]) {
        let (left, right) = (arrays.left, arrays.right);
        let left_sigs = deleted.iter().map(|&i| self.item_sig(&left[i], i, true));
        let right_sigs = inserted.iter().map(|&j| self.item_sig(&right[j], j, false));
        let nodes: Vec<&Node> = inserted.iter().map(|&j| &right[j]).collect();
        let mut successors = Successors::new(left_sigs.collect(), right_sigs.collect(), &nodes);
        if let (&[i], &[j]) = (deleted, inserted) {
            // One object replaced by another with the same properties, in the
            // same place, is an edit even when no value survived, unless
            // either has an identifier or turns up elsewhere (a move).
            let no_id = |s: &Option<Sig>| s.as_ref().is_some_and(|s| s.id.is_none());
            successors.replaced = same_keys(&left[i], &right[j])
                && no_id(&successors.left_sigs[0])
                && no_id(&successors.right_sigs[0])
                && arrays.both_unique(i, j);
        }

        let mut from = 0;
        for (p, &i) in deleted.iter().enumerate() {
            match successors.find(p, &left[i], from) {
                Some(q) => {
                    for &j in &inserted[from..q] {
                        self.insert_item(arrays, j);
                    }
                    self.pair(left, right, i, inserted[q], arrays.patched);
                    arrays.patched += 1;
                    from = q + 1;
                }
                None => self.remove_item(arrays, i),
            }
        }
        for &j in &inserted[from..] {
            self.insert_item(arrays, j);
        }
    }

    pub(super) fn item_sig(&self, n: &'a Node, i: usize, left: bool) -> Option<Sig> {
        if !matches!(n.value, Value::Object(_)) {
            return None;
        }
        let mut segs = if left {
            self.ls.clone()
        } else {
            self.rs.clone()
        };
        segs.push(Seg::Index(i));
        self.cmp.sig(n, &mut segs)
    }

    /// Report item `i` as removed, unless it is ignored: then it stays where
    /// it is when the patch is applied.
    fn remove_item(&mut self, arrays: &mut Arrays<'a>, i: usize) {
        let ln = self.push_l(Seg::Index(i));
        let pn = self.push_ptr(&arrays.patched.to_string());
        if self.ignored_l() {
            arrays.patched += 1;
        } else {
            let change = self.changes.len();
            arrays.removed.push(Reported { change, item: i });
            self.removed(&arrays.left[i], arrays.left[i].span);
            self.patch.push(PatchOp::remove(&self.ptr));
        }
        self.ptr.truncate(pn);
        self.pop_l(ln);
    }

    fn insert_item(&mut self, arrays: &mut Arrays<'a>, j: usize) {
        let rn = self.push_r(Seg::Index(j));
        let pn = self.push_ptr(&arrays.patched.to_string());
        if !self.ignored_r() {
            let item = &arrays.right[j];
            let change = self.changes.len();
            arrays.added.push(Reported { change, item: j });
            self.added(item, item.span);
            self.patch.push(PatchOp::add(&self.ptr, raw_json(item)));
            arrays.patched += 1;
        }
        self.ptr.truncate(pn);
        self.pop_r(rn);
    }

    fn note_pair(&mut self, i: usize, j: usize) {
        if let Some(rec) = &mut self.record {
            if rec.path == self.lpath {
                rec.pairs.push((i, j));
            }
        }
    }

    /// Compare item `i` with item `j`, which is at `patched` when the patch
    /// is applied.
    pub(super) fn pair(
        &mut self,
        la: &'a [Node],
        ra: &'a [Node],
        i: usize,
        j: usize,
        patched: usize,
    ) {
        self.note_pair(i, j);
        let ln = self.push_l(Seg::Index(i));
        let rn = self.push_r(Seg::Index(j));
        let pn = self.push_ptr(&patched.to_string());
        self.node(&la[i], &ra[j], la[i].span, ra[j].span);
        self.ptr.truncate(pn);
        self.pop_r(rn);
        self.pop_l(ln);
    }
}
