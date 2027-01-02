use super::{Owner, Printed};
use crate::seqdiff::{self, Op};
use crate::side::Side;

/// One row of the side-by-side view: the line of each document in it. There
/// are millions of rows, so the numbers are stored small.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    left: u32,
    right: u32,
}

/// The document has no line in the row.
const NO_LINE: u32 = u32::MAX;

impl Row {
    fn new(left: Option<usize>, right: Option<usize>) -> Row {
        let small = |line: Option<usize>| match line {
            Some(line) => u32::try_from(line).expect("line numbers fit a u32"),
            None => NO_LINE,
        };
        Row {
            left: small(left),
            right: small(right),
        }
    }

    /// The number (from 0) of one document's line in the row.
    pub fn line(self, side: Side) -> Option<usize> {
        let line = match side {
            Side::Left => self.left,
            Side::Right => self.right,
        };
        (line != NO_LINE).then_some(line as usize)
    }
}

/// Line two printed documents up into rows.
pub(crate) fn align(left: &Printed, right: &Printed) -> Vec<Row> {
    let mut rows = Vec::with_capacity(left.line_count().max(right.line_count()));
    let mut block = Block::default();
    for op in seqdiff::diff(&left.align_keys(), &right.align_keys()) {
        match op {
            Op::Delete(i) => block.left.push(i),
            Op::Insert(j) => block.right.push(j),
            Op::Equal(i, j) => {
                std::mem::take(&mut block).lay_out(left, right, &mut rows);
                rows.push(Row::new(Some(i), Some(j)));
            }
        }
    }
    block.lay_out(left, right, &mut rows);
    rows.shrink_to_fit();
    rows
}

/// Lines between two aligned rows.
#[derive(Default)]
struct Block {
    left: Vec<usize>,
    right: Vec<usize>,
}

/// What to do with the next line of each side.
enum Place {
    Together,
    LeftAlone,
    RightAlone,
}

impl Block {
    /// Lines owned by the same change sit side by side; lines of a change
    /// that exists on one side only (added or removed) stack.
    fn lay_out(self, left: &Printed, right: &Printed, rows: &mut Vec<Row>) {
        let mut lefts = self.left.into_iter().peekable();
        let mut rights = self.right.into_iter().peekable();
        let mut last_pair = None;
        while let (Some(&l), Some(&r)) = (lefts.peek(), rights.peek()) {
            let place = place(left, l, right, r, last_pair);
            if matches!(place, Place::Together) {
                last_pair = Some(left.owner(l));
            }
            let l = lefts.next_if(|_| !matches!(place, Place::RightAlone));
            let r = rights.next_if(|_| !matches!(place, Place::LeftAlone));
            rows.push(Row::new(l, r));
        }
        rows.extend(lefts.map(|l| Row::new(Some(l), None)));
        rows.extend(rights.map(|r| Row::new(None, Some(r))));
    }
}

/// `last_pair` is the owner of the rows just paired: what is left of that
/// change on one side finishes before anything else starts.
fn place(left: &Printed, l: usize, right: &Printed, r: usize, last_pair: Option<Owner>) -> Place {
    let (a, b) = (left.owner(l), right.owner(r));
    let unchanged = |o: Owner| o.change().is_none();
    if left.is_moved(l) {
        Place::LeftAlone
    } else if right.is_moved(r) {
        Place::RightAlone
    } else if unchanged(a) && unchanged(b) {
        // Equal ones were lined up, so these have nothing to do with each
        // other: a property that is ignored, for example.
        match left.can_share_row(l, right, r) {
            true => Place::Together,
            false => Place::LeftAlone,
        }
    } else if a == b {
        Place::Together
    } else if last_pair == Some(b) {
        Place::RightAlone
    } else if last_pair == Some(a) || missing_from(right, a) {
        Place::LeftAlone
    } else if missing_from(left, b) {
        Place::RightAlone
    } else {
        Place::Together
    }
}

/// True when `owner` is a change with no lines in `other`
/// (an addition seen from the left, or a removal seen from the right).
fn missing_from(other: &Printed, owner: Owner) -> bool {
    owner
        .change()
        .is_some_and(|i| other.change_line[i].is_none())
}
