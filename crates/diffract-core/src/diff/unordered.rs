//! Comparing arrays whose order does not count.

use std::collections::{HashMap, VecDeque};

use super::similar::{match_similar, Sig};
use super::walk::Walk;
use super::PatchOp;
use crate::json::{raw_json, Node};
use crate::path::Seg;

/// Equal hashes looked at for each item, so that long runs of the same item
/// stay fast.
const MAX_CANDIDATES: usize = 1000;

/// Which items of two arrays belong together.
struct Pairing {
    left_hashes: Vec<u64>,
    right_hashes: Vec<u64>,
    left_ignored: Vec<bool>,
    right_ignored: Vec<bool>,
    /// Per left item: the right item it pairs with.
    partner: Vec<Option<usize>>,
    right_used: Vec<bool>,
}

impl Pairing {
    fn pair(&mut self, i: usize, j: usize) {
        self.partner[i] = Some(j);
        self.right_used[j] = true;
    }

    fn left_free(&self) -> Vec<usize> {
        (0..self.partner.len())
            .filter(|&i| !self.left_ignored[i] && self.partner[i].is_none())
            .collect()
    }

    fn right_free(&self) -> Vec<usize> {
        (0..self.right_used.len())
            .filter(|&j| !self.right_ignored[j] && !self.right_used[j])
            .collect()
    }

    /// The right array in the left array's order; what has no partner comes
    /// last.
    fn right_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = self.partner.iter().flatten().copied().collect();
        order.extend((0..self.right_used.len()).filter(|&j| !self.right_used[j]));
        order
    }
}

impl<'a, 'o> Walk<'a, 'o> {
    pub(super) fn array_unordered(&mut self, la: &'a [Node], ra: &'a [Node]) {
        let mut pairing = Pairing {
            left_hashes: self.hashes(la, &self.ls),
            right_hashes: self.hashes(ra, &self.rs),
            left_ignored: self.ignored_items(la, &self.ls),
            right_ignored: self.ignored_items(ra, &self.rs),
            partner: vec![None; la.len()],
            right_used: vec![false; ra.len()],
        };
        if self.cmp.match_key().is_some() {
            self.pair_by_key(&mut pairing, la, ra);
        }
        self.pair_equal(&mut pairing, la, ra);
        self.pair_similar(&mut pairing, la, ra);

        // Modifications first (the original indices are still valid for the
        // patch), then removals from the end, then additions.
        for (i, partner) in pairing.partner.iter().enumerate() {
            if let Some(j) = *partner {
                self.pair(la, ra, i, j, i);
            }
        }
        self.remove_items(la, &pairing.left_free());
        self.add_items(ra, &pairing.right_free());

        let order = pairing.right_order();
        if order.iter().enumerate().any(|(k, &j)| k != j) {
            self.hints.arrays.insert(self.rpath.clone(), order);
        }
    }

    fn ignored_items(&self, items: &[Node], segs: &[Seg<'a>]) -> Vec<bool> {
        if self.cmp.ign.is_empty() {
            return vec![false; items.len()];
        }
        let mut segs = segs.to_vec();
        (0..items.len())
            .map(|i| {
                segs.push(Seg::Index(i));
                let ignored = self.cmp.ignored(&segs);
                segs.pop();
                ignored
            })
            .collect()
    }

    /// Pair by match key; of several items with one key, equal ones first.
    fn pair_by_key(&self, pairing: &mut Pairing, la: &[Node], ra: &[Node]) {
        let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
        for j in pairing.right_free() {
            if let Some(key) = self.cmp.item_key(&ra[j]) {
                by_key.entry(key).or_default().push(j);
            }
        }
        let mut waiting: Vec<(usize, String)> = Vec::new();
        for i in pairing.left_free() {
            let Some(key) = self.cmp.item_key(&la[i]) else {
                continue;
            };
            let Some(list) = by_key.get_mut(&key) else {
                continue;
            };
            let equal = list
                .iter()
                .take(MAX_CANDIDATES)
                .position(|&j| pairing.right_hashes[j] == pairing.left_hashes[i]);
            match equal {
                Some(at) => pairing.pair(i, list.remove(at)),
                None => waiting.push((i, key)),
            }
        }
        for list in by_key.values_mut() {
            list.reverse();
        }
        for (i, key) in waiting {
            if let Some(j) = by_key.get_mut(&key).and_then(Vec::pop) {
                pairing.pair(i, j);
            }
        }
    }

    fn pair_equal(&self, pairing: &mut Pairing, la: &'a [Node], ra: &'a [Node]) {
        let mut by_hash: HashMap<u64, VecDeque<usize>> = HashMap::new();
        for j in pairing.right_free() {
            let hash = pairing.right_hashes[j];
            by_hash.entry(hash).or_default().push_back(j);
        }
        for i in pairing.left_free() {
            let Some(candidates) = by_hash.get_mut(&pairing.left_hashes[i]) else {
                continue;
            };
            let equal = candidates.iter().take(MAX_CANDIDATES).position(|&j| {
                let (mut ls, mut rs) = (self.ls.clone(), self.rs.clone());
                ls.push(Seg::Index(i));
                rs.push(Seg::Index(j));
                self.cmp.equal(&la[i], &ra[j], &mut ls, &mut rs)
            });
            if let Some(j) = equal.and_then(|at| candidates.remove(at)) {
                pairing.pair(i, j);
            }
        }
    }

    /// Pair leftover objects that are mostly the same, so an item with one
    /// changed field reads as "changed", not removed + added.
    fn pair_similar(&self, pairing: &mut Pairing, la: &'a [Node], ra: &'a [Node]) {
        let sigs = |items: &'a [Node], free: Vec<usize>, left: bool| -> Vec<(usize, Sig)> {
            free.into_iter()
                .filter_map(|i| Some((i, self.item_sig(&items[i], i, left)?)))
                .collect()
        };
        let left = sigs(la, pairing.left_free(), true);
        let right = sigs(ra, pairing.right_free(), false);
        for (i, j) in match_similar(&left, &right) {
            pairing.pair(i, j);
        }
    }

    fn remove_items(&mut self, la: &'a [Node], items: &[usize]) {
        for &i in items {
            let ln = self.push_l(Seg::Index(i));
            self.removed(&la[i], la[i].span);
            self.pop_l(ln);
        }
        for &i in items.iter().rev() {
            let pn = self.push_ptr(&i.to_string());
            self.patch.push(PatchOp::remove(&self.ptr));
            self.ptr.truncate(pn);
        }
    }

    fn add_items(&mut self, ra: &'a [Node], items: &[usize]) {
        for &j in items {
            let rn = self.push_r(Seg::Index(j));
            self.added(&ra[j], ra[j].span);
            let pn = self.push_ptr("-");
            self.patch.push(PatchOp::add(&self.ptr, raw_json(&ra[j])));
            self.ptr.truncate(pn);
            self.pop_r(rn);
        }
    }
}
