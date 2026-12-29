//! Sorting and filtering the rows of a table.

use std::borrow::Cow;
use std::cmp::Ordering;

use super::{RowStatus, Table};
use crate::json::{Node, Value};

fn unquote(s: &str) -> Cow<'_, str> {
    // A long string is cut, and then has no quote at the end.
    if let Some(start) = s.strip_prefix('"').and_then(|s| s.strip_suffix('…')) {
        return Cow::Borrowed(start);
    }
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        match crate::json::parse(s, Default::default()) {
            Ok(Node {
                value: Value::String(t),
                ..
            }) => Cow::Owned(t),
            _ => Cow::Borrowed(s),
        }
    } else {
        Cow::Borrowed(s)
    }
}

/// How a whole column sorts: as numbers or dates only if every filled cell
/// is one, otherwise as text. Deciding per column keeps the order consistent.
enum Keys<'t> {
    Numbers(Vec<Option<f64>>),
    Text(Vec<Option<Cow<'t, str>>>),
}

impl<'t> Keys<'t> {
    fn new(cells: Vec<Option<&'t str>>) -> Keys<'t> {
        // null sorts with the empty cells.
        let texts: Vec<Option<Cow<'t, str>>> = cells
            .into_iter()
            .map(|c| c.filter(|s| *s != "null").map(unquote))
            .collect();
        let all = |f: fn(&str) -> Option<f64>| -> Option<Vec<Option<f64>>> {
            texts
                .iter()
                .map(|t| match t {
                    Some(t) => f(t).map(Some),
                    None => Some(None),
                })
                .collect()
        };
        let number = |s: &str| s.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        match all(number).or_else(|| all(crate::sort::parse_date)) {
            Some(v) => Keys::Numbers(v),
            None => Keys::Text(texts),
        }
    }
    fn is_empty(&self, i: usize) -> bool {
        match self {
            Keys::Numbers(v) => v[i].is_none(),
            Keys::Text(v) => v[i].is_none(),
        }
    }
    fn cmp(&self, a: usize, b: usize) -> Ordering {
        match self {
            Keys::Numbers(v) => v[a].unwrap_or(0.0).total_cmp(&v[b].unwrap_or(0.0)),
            Keys::Text(v) => crate::sort::natural_cmp(
                v[a].as_deref().unwrap_or(""),
                v[b].as_deref().unwrap_or(""),
            ),
        }
    }
}

/// A column to sort by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortBy {
    pub column: usize,
    pub descending: bool,
}

/// Which rows of a table to show, and in what order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Arrangement {
    /// `None` keeps the order of the documents.
    pub sort: Option<SortBy>,
    pub changed_only: bool,
}

impl Table {
    /// Indices into `rows`, in display order.
    pub fn arrange(&self, how: Arrangement) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.rows.len())
            .filter(|&i| !how.changed_only || self.rows[i].status != RowStatus::Same)
            .collect();
        let Some(by) = how.sort.filter(|s| s.column < self.columns.len()) else {
            return order;
        };
        let cells = self.rows.iter().map(|r| r.cells[by.column].current());
        let keys = Keys::new(cells.collect());
        // Empty cells stay last in both directions.
        order.sort_by(|&a, &b| {
            keys.is_empty(a).cmp(&keys.is_empty(b)).then_with(|| {
                let o = keys.cmp(a, b);
                if by.descending {
                    o.reverse()
                } else {
                    o
                }
            })
        });
        order
    }

    /// The row that shows a change.
    pub fn row_of_change(&self, change: usize) -> Option<usize> {
        self.rows.iter().position(|r| {
            r.change == Some(change) || r.cells.iter().any(|c| c.change == Some(change))
        })
    }
}
