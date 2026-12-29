//! Lining up array items when numbers may differ a little.
//!
//! Which numbers are close enough cannot be told from hashes: 1.0 may equal
//! 1.1, and 1.1 may equal 1.2, without 1.0 being equal to 1.2. So items are
//! compared with each other here, as long as they do not differ too much.

use std::ops::Range;

use super::array::{next_block, Arrays};
use super::cmp::Cmp;
use super::hash::IGNORED;
use super::walk::Walk;
use crate::path::Seg;
use crate::seqdiff::{self, Op};

impl<'a> Walk<'a, '_> {
    pub(super) fn align(&self, arrays: &Arrays<'a>) -> Vec<Op> {
        let Some(loose) = &arrays.loose_hashes else {
            return seqdiff::diff(&arrays.left_hashes, &arrays.right_hashes);
        };
        let mut items = Items {
            cmp: self.cmp,
            arrays,
            loose,
            left_path: self.ls.clone(),
            right_path: self.rs.clone(),
        };
        let mut ops = Vec::new();
        items.align(0..arrays.left.len(), 0..arrays.right.len(), &mut ops);
        ops
    }
}

struct Items<'w, 'a> {
    cmp: &'w Cmp<'w>,
    arrays: &'w Arrays<'a>,
    loose: &'w (Vec<u64>, Vec<u64>),
    left_path: Vec<Seg<'a>>,
    right_path: Vec<Seg<'a>>,
}

impl Items<'_, '_> {
    fn are_equal(&mut self, i: usize, j: usize) -> bool {
        let hash = self.loose.0[i];
        if hash != self.loose.1[j] || hash == IGNORED {
            return hash == self.loose.1[j];
        }
        self.left_path.push(Seg::Index(i));
        self.right_path.push(Seg::Index(j));
        let (l, r) = (&self.arrays.left[i], &self.arrays.right[j]);
        let paths = (&mut self.left_path, &mut self.right_path);
        let equal = self.cmp.equal(l, r, paths.0, paths.1);
        self.left_path.pop();
        self.right_path.pop();
        equal
    }

    fn align(&mut self, left: Range<usize>, right: Range<usize>, ops: &mut Vec<Op>) {
        if let Some(found) = self.align_closely(&left, &right) {
            ops.extend(found);
            return;
        }
        // Items that are the same to the last digit split it into parts.
        let arrays = self.arrays;
        let (l, r) = (
            &arrays.left_hashes[left.clone()],
            &arrays.right_hashes[right.clone()],
        );
        let found = moved_by(seqdiff::diff(l, r), left.start, right.start);
        let mut k = 0;
        while k < found.len() {
            if let Op::Equal(..) = found[k] {
                ops.push(found[k]);
                k += 1;
                continue;
            }
            let (deleted, inserted) = next_block(&found, &mut k);
            let (left, right) = (range(&deleted), range(&inserted));
            ops.extend(self.align_closely(&left, &right).unwrap_or_else(|| {
                let (l, r) = (&self.loose.0[left.clone()], &self.loose.1[right.clone()]);
                moved_by(seqdiff::diff(l, r), left.start, right.start)
            }));
        }
    }

    fn align_closely(&mut self, left: &Range<usize>, right: &Range<usize>) -> Option<Vec<Op>> {
        let ops = seqdiff::diff_by(left.len(), right.len(), |i, j| {
            self.are_equal(left.start + i, right.start + j)
        })?;
        Some(moved_by(ops, left.start, right.start))
    }
}

/// Indices that follow each other, as a range.
fn range(indices: &[usize]) -> Range<usize> {
    indices.first().map_or(0..0, |&i| i..i + indices.len())
}

fn moved_by(mut ops: Vec<Op>, left: usize, right: usize) -> Vec<Op> {
    for op in &mut ops {
        match op {
            Op::Equal(i, j) => (*i, *j) = (*i + left, *j + right),
            Op::Delete(i) => *i += left,
            Op::Insert(j) => *j += right,
        }
    }
    ops
}
