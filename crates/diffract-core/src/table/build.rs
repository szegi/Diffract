//! Pairing items into rows.

use std::collections::{HashMap, HashSet};

use super::links::Links;
use super::{ArrayId, Cell, Row, RowStatus, Table, VALUE_COLUMN};
use crate::diff::{self, Cmp, Options, Recorded};
use crate::json::{compact, Node, Value};
use crate::side::{Side, Sides};
use crate::Comparison;

/// Longest text of a cell.
const CELL: usize = 160;

const MAX_COLUMNS: usize = 80;

/// The table of one array, or `None` when neither document has it. Changes
/// hidden by the field filter do not mark cells.
pub fn build(
    trees: &Sides<Node>,
    opts: &Options,
    comparison: &Comparison,
    id: &ArrayId,
) -> Option<Table> {
    let paired = how_items_paired(trees, opts, &comparison.array_paths, id);
    let paths = Sides::new(
        (id.side == Side::Left).then(|| id.path.clone()),
        paired.right_path,
    );
    let found = Sides::from_fn(|side| items(&trees[side], paths[side].as_deref()?));
    if found.left.is_none() && found.right.is_none() {
        return None;
    }
    let items = Sides::from_fn(|side| found[side].unwrap_or(&[]));
    let visible = comparison
        .changes
        .iter()
        .enumerate()
        .filter(|(index, _)| !comparison.hidden[*index]);
    let links = Links::new(paired.pairs, &paths, visible);
    let (columns, truncated_columns) = columns(&items);
    let rows = row_order(&items, &links)
        .into_iter()
        .map(|pair| row(&items, &columns, &links, pair))
        .collect();
    Some(Table {
        id: id.clone(),
        columns,
        rows,
        truncated_columns,
    })
}

fn items<'n>(root: &'n Node, path: &str) -> Option<&'n [Node]> {
    match &crate::path::find(root, path)?.value {
        Value::Array(items) => Some(items),
        _ => None,
    }
}

/// The pairs the comparison made in this array, and the path of the array it
/// was compared with.
fn how_items_paired(
    trees: &Sides<Node>,
    opts: &Options,
    moved_arrays: &HashMap<String, String>,
    id: &ArrayId,
) -> Recorded {
    if id.side == Side::Right {
        return Recorded {
            right_path: Some(id.path.clone()),
            ..Recorded::default()
        };
    }
    let (cmp, _) = Cmp::new(opts);
    let (_, mut recorded) = diff::diff_recording(&trees.left, &trees.right, &cmp, &id.path);
    // Never compared (the items holding them were removed and added): show
    // both lists all the same.
    if recorded.right_path.is_none() && !moved_arrays.values().any(|path| *path == id.path) {
        recorded.right_path = Some(id.path.clone());
    }
    recorded
}

/// Properties in order of first appearance, and whether some were left out.
fn columns(items: &Sides<&[Node]>) -> (Vec<String>, bool) {
    let mut columns = Vec::new();
    let mut seen = HashSet::new();
    for item in items.left.iter().chain(items.right) {
        let keys: Vec<&str> = match &item.value {
            Value::Object(members) => members.iter().map(|m| m.key.as_str()).collect(),
            _ => vec![VALUE_COLUMN],
        };
        for key in keys {
            if seen.contains(key) {
                continue;
            }
            if columns.len() == MAX_COLUMNS {
                return (columns, true);
            }
            seen.insert(key);
            columns.push(key.to_string());
        }
    }
    (columns, false)
}

/// Pairs in the right document's order, with removed items slotted in after
/// their left neighbour.
fn row_order(items: &Sides<&[Node]>, links: &Links) -> Vec<Sides<Option<usize>>> {
    let mut removed_after: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
    let mut neighbour = None;
    for l in 0..items.left.len() {
        match links.right_of(l) {
            Some(r) => neighbour = Some(r),
            None => removed_after.entry(neighbour).or_default().push(l),
        }
    }
    let mut order = Vec::with_capacity(items.left.len().max(items.right.len()));
    let mut take_removed = |after, order: &mut Vec<_>| {
        let removed = removed_after.remove(&after).unwrap_or_default();
        order.extend(removed.into_iter().map(|l| Sides::new(Some(l), None)));
    };
    take_removed(None, &mut order);
    for r in 0..items.right.len() {
        order.push(Sides::new(links.left_of(r), Some(r)));
        take_removed(Some(r), &mut order);
    }
    order
}

fn row(
    items: &Sides<&[Node]>,
    columns: &[String],
    links: &Links,
    pair: Sides<Option<usize>>,
) -> Row {
    let nodes = Sides::from_fn(|side| pair[side].and_then(|i| items[side].get(i)));
    let text = |side: Side, column: &str| Some(compact(property(nodes[side]?, column)?, CELL));
    let cells: Vec<Cell> = columns
        .iter()
        .map(|column| Cell {
            left: text(Side::Left, column),
            right: text(Side::Right, column),
            change: links.cell(pair, column),
        })
        .collect();
    let (status, change) = match (pair.left, pair.right) {
        (Some(l), None) => (RowStatus::Removed, links.removed(l)),
        (None, Some(r)) => (RowStatus::Added, links.added(r)),
        (Some(l), Some(r)) => match (links.moved(l), links.changed(l, r)) {
            (Some(change), _) => (RowStatus::Moved, Some(change)),
            (None, Some(change)) => (RowStatus::Changed, Some(change)),
            (None, None) => (RowStatus::Same, None),
        },
        (None, None) => (RowStatus::Same, None),
    };
    Row {
        status,
        left: pair.left,
        right: pair.right,
        change,
        cells,
    }
}

/// The last property with this name, as JSON readers take it.
fn property<'n>(item: &'n Node, column: &str) -> Option<&'n Node> {
    match &item.value {
        Value::Object(members) => members
            .iter()
            .rev()
            .find(|m| m.key == column)
            .map(|m| &m.node),
        _ if column == VALUE_COLUMN => Some(item),
        _ => None,
    }
}
