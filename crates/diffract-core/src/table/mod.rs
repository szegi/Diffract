//! Table view: an array of objects from both documents, one row per item,
//! one column per property, with rows paired the way the comparison paired
//! them.

mod arrange;
mod arrays;
mod build;
mod links;
#[cfg(test)]
mod tests;

use crate::side::Side;

pub use arrange::{Arrangement, SortBy};
pub use arrays::{arrays, ArrayInfo, Arrays};
pub use build::build;

/// Column used for items that are not objects.
pub const VALUE_COLUMN: &str = "(value)";

/// Which array a table shows: its path, and the document that path is in.
/// Arrays that exist in both documents go by their path in the left one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArrayId {
    pub side: Side,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowStatus {
    Same,
    Changed,
    Added,
    Removed,
    Moved,
}

#[derive(Debug, Clone)]
pub struct Cell {
    pub left: Option<String>,
    pub right: Option<String>,
    /// Index of the first change touching this cell, if any.
    pub change: Option<usize>,
}

impl Cell {
    /// The value to show where only one fits.
    pub fn current(&self) -> Option<&str> {
        self.right.as_deref().or(self.left.as_deref())
    }
}

#[derive(Debug, Clone)]
pub struct Row {
    pub status: RowStatus,
    pub left: Option<usize>,
    pub right: Option<usize>,
    pub change: Option<usize>,
    pub cells: Vec<Cell>,
}

pub struct Table {
    pub id: ArrayId,
    pub columns: Vec<String>,
    /// In the order of the right document.
    pub rows: Vec<Row>,
    pub truncated_columns: bool,
}

impl Table {
    pub fn count(&self, status: RowStatus) -> usize {
        self.rows.iter().filter(|r| r.status == status).count()
    }
}
