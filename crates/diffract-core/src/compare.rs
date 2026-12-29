//! One comparison: the differences, both documents as printed, and the rows
//! that line them up.

use std::collections::HashMap;

use crate::diff::{self, Change, Hints, Options, PatchOp};
use crate::json::Node;
use crate::render::{self, Filter, Layout, Marks, Printed, Row};
use crate::side::{Side, Sides};

/// Everything produced by one comparison.
pub struct Comparison {
    pub changes: Vec<Change>,
    /// Per change: hidden by the field filter.
    pub hidden: Vec<bool>,
    /// Per change: the first row that shows it.
    pub change_rows: Vec<Option<usize>>,
    pub patch: Vec<PatchOp>,
    pub printed: Sides<Printed>,
    pub rows: Vec<Row>,
    /// A field filter was applied to the printed documents.
    pub filtering: bool,
    /// Matching fields across both documents.
    pub matches: usize,
    /// Ignore paths that could not be understood.
    pub pattern_errors: Vec<String>,
    /// Layout of the right document that lines it up with the left one.
    pub(crate) hints: Hints,
    /// Arrays whose path differs between the documents, left to right.
    pub(crate) array_paths: HashMap<String, String>,
}

pub fn compare_nodes(left: &Node, right: &Node, opts: &Options) -> Comparison {
    let (cmp, pattern_errors) = diff::Cmp::new(opts);
    let found = diff::diff(left, right, &cmp);
    let filters = build_filters(left, right, opts);
    let print = |side: Side, root: &Node, hints| {
        let layout = Layout {
            indent: opts.indent,
            sort_keys: opts.sort_keys,
            hints,
            filter: filters.as_ref().map(|f| &f[side]),
            raw: false,
        };
        let marks = Marks::new(side, &found.changes, &cmp.ign);
        let mut printed = render::print(root, &layout, Some(&marks));
        marks.share_lines(&mut printed);
        printed
    };
    let mut printed = Sides::new(
        print(Side::Left, left, None),
        print(Side::Right, right, Some(&found.right_hints)),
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
        patch: found.patch,
        printed,
        rows,
        filtering: filters.is_some(),
        matches: filters.map_or(0, |f| f.left.matches + f.right.matches),
        pattern_errors,
        hints: found.right_hints,
        array_paths: found.array_paths,
        changes: found.changes,
    }
}

fn build_filters(left: &Node, right: &Node, opts: &Options) -> Option<Sides<Filter>> {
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
