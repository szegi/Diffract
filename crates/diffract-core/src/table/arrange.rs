//! Sorting and filtering the rows of a table.

use std::borrow::Cow;
use std::cmp::Ordering;

use super::{RowStatus, Table};
use crate::json::{Decimal, Node, Value};
use crate::sort::{exact_number, natural_cmp, parse_date};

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
    Numbers(Vec<Option<Decimal>>),
    Dates(Vec<Option<f64>>),
    Text(Vec<Option<Cow<'t, str>>>),
}

impl<'t> Keys<'t> {
    fn new(cells: Vec<Option<&'t str>>) -> Keys<'t> {
        // null sorts with the empty cells.
        let texts: Vec<Option<Cow<'t, str>>> = cells
            .into_iter()
            .map(|c| c.filter(|s| *s != "null").map(unquote))
            .collect();
        if let Some(numbers) = all(&texts, exact_number) {
            Keys::Numbers(numbers)
        } else if let Some(dates) = all(&texts, parse_date) {
            Keys::Dates(dates)
        } else {
            Keys::Text(texts)
        }
    }
    fn is_empty(&self, i: usize) -> bool {
        match self {
            Keys::Numbers(v) => v[i].is_none(),
            Keys::Dates(v) => v[i].is_none(),
            Keys::Text(v) => v[i].is_none(),
        }
    }
    fn cmp(&self, a: usize, b: usize) -> Ordering {
        match self {
            Keys::Numbers(v) => v[a].cmp(&v[b]),
            Keys::Dates(v) => v[a].unwrap_or(0.0).total_cmp(&v[b].unwrap_or(0.0)),
            Keys::Text(v) => {
                natural_cmp(v[a].as_deref().unwrap_or(""), v[b].as_deref().unwrap_or(""))
            }
        }
    }
}

/// Read every filled cell, or none if one of them is something else.
fn all<T>(texts: &[Option<Cow<str>>], read: impl Fn(&str) -> Option<T>) -> Option<Vec<Option<T>>> {
    let cell = |text: &Option<Cow<str>>| match text {
        Some(text) => read(text).map(Some),
        None => Some(None),
    };
    texts.iter().map(cell).collect()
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
