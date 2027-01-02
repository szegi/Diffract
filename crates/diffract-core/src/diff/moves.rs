//! Recognising array items that changed position.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::array::{Arrays, Reported};
use super::similar::{match_similar, Sig};
use super::walk::Walk;
use super::{Change, ChangeKind};
use crate::path::Seg;

/// A removed and an added item that are one item in two places.
struct Move {
    removed: Reported,
    added: Reported,
    edited: bool,
}

impl<'a, 'o> Walk<'a, 'o> {
    /// Turn "removed [i]" + "added [j]" of the same (or a very similar) item
    /// into one "moved". The patch keeps its remove/add operations. The
    /// changes of this array start at `first_change`.
    pub(super) fn find_moves(&mut self, arrays: &Arrays<'a>, first_change: usize) {
        let (mut moves, unmatched) = self.exact_moves(arrays);
        moves.extend(self.edited_moves(arrays, &unmatched, &moves));
        for m in &moves {
            self.turn_into_move(m);
        }
        if moves.is_empty() {
            return;
        }
        let inside: HashMap<usize, Range<usize>> = moves
            .iter()
            .map(|m| (m.removed.change, self.changes_inside(arrays, m)))
            .collect();
        let merged = moves.iter().map(|m| m.added.change).collect();
        self.regroup(first_change, &merged, &inside);
    }

    /// Items that moved without an edit, and the removed items that did not.
    fn exact_moves(&self, arrays: &Arrays<'a>) -> (Vec<Move>, Vec<Reported>) {
        let items = |list: &[Reported]| list.iter().map(|r| r.item).collect::<Vec<_>>();
        let (removed, added) = (items(&arrays.removed), items(&arrays.added));
        let mut matcher = self.matcher(arrays.left, arrays.right);
        let partners: HashMap<usize, usize> = matcher.pairs(&removed, &added).into_iter().collect();
        let added: HashMap<usize, Reported> = arrays.added.iter().map(|r| (r.item, *r)).collect();
        let (mut moves, mut unmatched) = (Vec::new(), Vec::new());
        for &removed in &arrays.removed {
            match partners.get(&removed.item) {
                Some(partner) => moves.push(Move {
                    removed,
                    added: added[partner],
                    edited: false,
                }),
                None => unmatched.push(removed),
            }
        }
        (moves, unmatched)
    }

    /// Objects that moved and were edited too.
    fn edited_moves(&self, arrays: &Arrays<'a>, removed: &[Reported], exact: &[Move]) -> Vec<Move> {
        let taken: HashSet<usize> = exact.iter().map(|m| m.added.change).collect();
        let left: Vec<(usize, Sig)> = removed
            .iter()
            .enumerate()
            .filter_map(|(k, r)| Some((k, self.item_sig(&arrays.left[r.item], r.item, true)?)))
            .collect();
        let right: Vec<(usize, Sig)> = arrays
            .added
            .iter()
            .enumerate()
            .filter(|(_, r)| !taken.contains(&r.change))
            .filter_map(|(k, r)| Some((k, self.item_sig(&arrays.right[r.item], r.item, false)?)))
            .collect();
        match_similar(&left, &right)
            .into_iter()
            .map(|(p, q)| Move {
                removed: removed[p],
                added: arrays.added[q],
                edited: true,
            })
            .collect()
    }

    /// The "removed" change becomes the move; the "added" one is dropped
    /// later.
    fn turn_into_move(&mut self, m: &Move) {
        let added = self.changes[m.added.change].clone();
        let change = &mut self.changes[m.removed.change];
        change.kind = ChangeKind::Moved;
        change.right_path = added.right_path;
        change.right_value = added.right_value;
        change.right_span = added.right_span;
        change.right_type = added.right_type;
        change.value_changed = m.edited;
    }

    /// Record the differences inside a moved item, and return where they are
    /// in the list. The patch already removes and re-adds the whole item.
    fn changes_inside(&mut self, arrays: &Arrays<'a>, m: &Move) -> Range<usize> {
        let (i, j) = (m.removed.item, m.added.item);
        let (l, r) = (&arrays.left[i], &arrays.right[j]);
        let patch_len = self.patch.len();
        let start = self.changes.len();
        let ln = self.push_l(Seg::Index(i));
        let rn = self.push_r(Seg::Index(j));
        self.node(l, r, l.span, r.span);
        self.pop_r(rn);
        self.pop_l(ln);
        self.patch.truncate(patch_len);
        start..self.changes.len()
    }

    /// Drop the "added" changes that were merged into a move, and list the
    /// differences inside a moved item right after it.
    fn regroup(
        &mut self,
        first: usize,
        merged: &HashSet<usize>,
        inside: &HashMap<usize, Range<usize>>,
    ) {
        let end = inside.values().map(|r| r.start).min().unwrap_or(first);
        let tail = self.changes.split_off(first);
        let mut tail: Vec<Option<Change>> = tail.into_iter().map(Some).collect();
        for at in (first..end).filter(|at| !merged.contains(at)) {
            self.changes.extend(tail[at - first].take());
            for k in inside.get(&at).cloned().into_iter().flatten() {
                self.changes.extend(tail[k - first].take());
            }
        }
    }
}
