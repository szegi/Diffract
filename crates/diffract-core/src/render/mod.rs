//! Pretty printing that remembers which difference each line belongs to, and
//! the rows that line two printed documents up.

mod align;
mod filter;
mod printed;
mod printer;

use std::collections::HashMap;

use crate::diff::{Change, ChangeKind, Hints};
use crate::path::IgnoreSet;
use crate::side::Side;

pub(crate) use align::align;
pub use align::Row;
pub use filter::{Filter, FilterMode};
pub use printed::{Line, Printed};
pub(crate) use printer::print;

/// What a printed line belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// No difference touches the line.
    Nobody,
    /// The line is inside an ignored path.
    Ignored,
    /// The difference with this index.
    Change(u32),
}

impl Owner {
    /// There are fewer differences than bytes in a document, whose positions
    /// are `u32` too.
    fn of_change(index: usize) -> Owner {
        Owner::Change(u32::try_from(index).expect("differences fit a u32"))
    }

    pub fn change(self) -> Option<usize> {
        match self {
            Owner::Change(index) => Some(index as usize),
            _ => None,
        }
    }
}

/// How a document is laid out.
#[derive(Default)]
pub(crate) struct Layout<'l> {
    /// Spaces per level; 0 means a tab.
    pub indent: usize,
    pub sort_keys: bool,
    /// Order of items and properties that lines up with the other document.
    pub hints: Option<&'l Hints>,
    /// Show only fields that match (and the parents that hold them).
    pub filter: Option<&'l Filter>,
    /// Print strings that were decoded as the strings they are.
    pub raw: bool,
}

/// The differences to mark while printing one document.
pub(crate) struct Marks<'c> {
    side: Side,
    changes: &'c [Change],
    ignored: &'c IgnoreSet,
    /// First change at each path.
    at: HashMap<&'c str, usize>,
}

impl<'c> Marks<'c> {
    pub fn new(side: Side, changes: &'c [Change], ignored: &'c IgnoreSet) -> Marks<'c> {
        let mut at = HashMap::new();
        for (index, change) in changes.iter().enumerate() {
            if let Some(path) = change.path_in(side) {
                at.entry(path).or_insert(index);
            }
        }
        Marks {
            side,
            changes,
            ignored,
            at,
        }
    }

    fn is(&self, owner: Owner, kind: ChangeKind) -> bool {
        owner.change().is_some_and(|i| self.changes[i].kind == kind)
    }

    /// Two changes can sit on one node (moved and reordered, say). The lines
    /// belong to the first, but both can be navigated to.
    pub fn share_lines(&self, printed: &mut Printed) {
        for (index, change) in self.changes.iter().enumerate() {
            if let Some(&first) = change.path_in(self.side).and_then(|p| self.at.get(p)) {
                printed.change_line[index] = printed.change_line[first];
            }
        }
    }
}

/// Plain pretty printing.
pub fn format(root: &crate::json::Node, indent: usize, sort_keys: bool) -> String {
    let layout = Layout {
        indent,
        sort_keys,
        ..Layout::default()
    };
    print(root, &layout, None).into_text()
}
