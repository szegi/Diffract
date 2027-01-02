//! One comparison: the differences, both documents as printed, and the rows
//! that line them up.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::diff::{self, Change, Display, Hints, Options, PatchOp};
use crate::json::Node;
use crate::path::IgnoreSet;
use crate::render::{self, Filter, Layout, Marks, Printed, Row};
use crate::side::{Side, Sides};
use crate::sort;

/// Everything produced by one comparison. What does not depend on the layout
/// is shared with the same comparison laid out in another way.
pub struct Comparison {
    pub changes: Arc<Vec<Change>>,
    /// Per change: hidden by the field filter.
    pub hidden: Vec<bool>,
    /// Per change: the first row that shows it.
    pub change_rows: Vec<Option<usize>>,
    pub patch: Arc<Vec<PatchOp>>,
    pub printed: Sides<Printed>,
    pub rows: Vec<Row>,
    /// A field filter was applied to the printed documents.
    pub filtering: bool,
    /// Matching fields across both documents.
    pub matches: usize,
    /// Ignore paths that could not be understood.
    pub pattern_errors: Arc<Vec<String>>,
    /// Layout of the right document that lines it up with the left one.
    pub(crate) hints: Arc<Hints>,
    /// Arrays whose path differs between the documents, left to right.
    pub(crate) array_paths: Arc<HashMap<String, String>>,
}

pub fn compare_nodes(left: &Node, right: &Node, opts: &Options) -> Comparison {
    let found = Differences::find(left, right, opts, None);
    found.lay_out(left, right, opts)
}

/// What a comparison finds, however it is shown.
pub(crate) struct Differences {
    changes: Arc<Vec<Change>>,
    patch: Arc<Vec<PatchOp>>,
    pattern_errors: Arc<Vec<String>>,
    hints: Arc<Hints>,
    array_paths: Arc<HashMap<String, String>>,
}

impl Differences {
    /// Gives up halfway, with a wrong result, when `stop` is set.
    pub fn find(
        left: &Node,
        right: &Node,
        opts: &Options,
        stop: Option<&AtomicBool>,
    ) -> Differences {
        let (mut cmp, mut pattern_errors) = diff::Cmp::new(opts);
        cmp.stop = stop;
        pattern_errors.extend(sort::rule_errors(&opts.sort_rules));
        let found = diff::diff(left, right, &cmp);
        Differences {
            changes: Arc::new(found.changes),
            patch: Arc::new(found.patch),
            pattern_errors: Arc::new(pattern_errors),
            hints: Arc::new(found.right_hints),
            array_paths: Arc::new(found.array_paths),
        }
    }

    pub fn of(comparison: &Comparison) -> Differences {
        Differences {
            changes: comparison.changes.clone(),
            patch: comparison.patch.clone(),
            pattern_errors: comparison.pattern_errors.clone(),
            hints: comparison.hints.clone(),
            array_paths: comparison.array_paths.clone(),
        }
    }

    /// Print both documents and line them up.
    pub fn lay_out(self, left: &Node, right: &Node, opts: &Options) -> Comparison {
        let display = &opts.display;
        let (ignored, _) = IgnoreSet::compile(&opts.ignore_paths);
        let filters = build_filters(left, right, display);
        let print = |side: Side, root: &Node, hints| {
            let layout = Layout {
                indent: display.indent,
                sort_keys: display.sort_keys,
                hints,
                filter: filters.as_ref().map(|f| &f[side]),
                raw: false,
            };
            let marks = Marks::new(side, &self.changes, &ignored);
            let mut printed = render::print(root, &layout, Some(&marks));
            marks.share_lines(&mut printed);
            printed
        };
        let mut printed = Sides::new(
            print(Side::Left, left, None),
            print(Side::Right, right, Some(&*self.hints)),
        );
        let rows = render::align(&printed.left, &printed.right);
        claim_lone_lines(&mut printed, &rows);

        let change_rows = change_rows(&printed, &rows);
        // With a filter on, a difference is shown only if one of its lines is.
        let hidden = change_rows
            .iter()
            .map(|row| filters.is_some() && row.is_none())
            .collect();
        Comparison {
            hidden,
            change_rows,
            patch: self.patch,
            printed,
            rows,
            filtering: filters.is_some(),
            matches: filters.map_or(0, |f| f.left.matches + f.right.matches),
            pattern_errors: self.pattern_errors,
            hints: self.hints,
            array_paths: self.array_paths,
            changes: self.changes,
        }
    }
}

fn build_filters(left: &Node, right: &Node, opts: &Display) -> Option<Sides<Filter>> {
    if opts.filter_query.trim().is_empty() {
        return None;
    }
    let build = |root| Filter::build(root, &opts.filter_query, opts.filter_mode);
    Some(Sides::new(build(left), build(right)))
}

/// Lines inside a renamed object that have no counterpart belong to it.
fn claim_lone_lines(printed: &mut Sides<Printed>, rows: &[Row]) {
    for row in rows {
        match (row.line(Side::Left), row.line(Side::Right)) {
            (Some(line), None) => printed.left.claim_for_renamed_parent(line),
            (None, Some(line)) => printed.right.claim_for_renamed_parent(line),
            _ => {}
        }
    }
}

/// The first row of every change, on whichever side comes first.
fn change_rows(printed: &Sides<Printed>, rows: &[Row]) -> Vec<Option<usize>> {
    let mut row_of = Sides::from_fn(|side| vec![0; printed[side].line_count()]);
    for (index, row) in rows.iter().enumerate() {
        for side in Side::BOTH {
            if let Some(line) = row.line(side) {
                row_of[side][line] = index;
            }
        }
    }
    let lines = printed.left.change_line.iter();
    lines
        .zip(&printed.right.change_line)
        .map(|(l, r)| {
            let left = l.map(|line| row_of.left[line]);
            let right = r.map(|line| row_of.right[line]);
            left.into_iter().chain(right).min()
        })
        .collect()
}
