//! Comparing arrays whose order does not count.

use std::collections::HashMap;

use super::matching::Matcher;
use super::similar::{match_similar, Sig};
use super::walk::Walk;
use super::PatchOp;
use crate::json::{raw_json, Node};
use crate::path::Seg;
use crate::side::Sides;

/// Which items of two arrays belong together.
struct Pairing {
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
            left_ignored: self.ignored_items(la, &self.ls),
            right_ignored: self.ignored_items(ra, &self.rs),
            partner: vec![None; la.len()],
            right_used: vec![false; ra.len()],
        };
        if self.cmp.match_key().is_some() {
            self.pair_by_key(&mut pairing, la, ra);
        }
        let (left, right) = (pairing.left_free(), pairing.right_free());
        for (i, j) in self.matcher(la, ra).pairs(&left, &right) {
            pairing.pair(i, j);
        }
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

    /// Finds equal items in the arrays that are being compared.
    pub(super) fn matcher(&self, la: &'a [Node], ra: &'a [Node]) -> Matcher<'o, 'o, 'a, 'a> {
        Matcher {
            cmp: self.cmp,
            left: la,
            right: ra,
            left_path: self.ls.clone(),
            right_path: self.rs.clone(),
        }
    }

    /// Pair by match key; of several items with one key, equal ones first.
    fn pair_by_key(&self, pairing: &mut Pairing, la: &'a [Node], ra: &'a [Node]) {
        let mut by_key: HashMap<String, Sides<Vec<usize>>> = HashMap::new();
        for i in pairing.left_free() {
            if let Some(key) = self.cmp.item_key(&la[i]) {
                by_key.entry(key).or_default().left.push(i);
            }
        }
        for j in pairing.right_free() {
            let key = self.cmp.item_key(&ra[j]);
            if let Some(same) = key.and_then(|key| by_key.get_mut(&key)) {
                same.right.push(j);
            }
        }
        for Sides { left, right } in by_key.into_values() {
            if left.len() > 1 || right.len() > 1 {
                for (i, j) in self.matcher(la, ra).pairs(&left, &right) {
                    pairing.pair(i, j);
                }
            }
            let left = left.into_iter().filter(|&i| pairing.partner[i].is_none());
            let right = right.into_iter().filter(|&j| !pairing.right_used[j]);
            let rest: Vec<(usize, usize)> = left.zip(right).collect();
            for (i, j) in rest {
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
