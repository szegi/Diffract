//! One against many: compare a baseline document with several others and
//! line the differences up by path.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::diff::{self, Change, ChangeKind, Cmp, KindCounts, Options};
use crate::json::{compact, Node};
use crate::path::{find, parents, parse_display, OwnedSeg};
use crate::session::prepare;
use crate::{parse, sort};

const MAX_ROWS: usize = 20_000;

/// A document to compare with the baseline.
#[derive(Debug, Clone)]
pub struct Target {
    pub name: String,
    pub text: String,
}

/// How one target differs from the baseline.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub kind: ChangeKind,
    /// What the target has instead; `None` when the value was removed.
    pub text: Option<String>,
    /// Tells values apart whose `text` had to be cut short.
    pub full: Option<u64>,
}

impl Cell {
    /// Nothing of the baseline's value is left.
    fn replaces_all(&self) -> bool {
        matches!(self.kind, ChangeKind::Removed | ChangeKind::Modified)
    }

    fn gone() -> Cell {
        Cell {
            kind: ChangeKind::Removed,
            text: None,
            full: None,
        }
    }

    fn changed_inside() -> Cell {
        Cell {
            kind: ChangeKind::Modified,
            text: Some("changed inside".into()),
            full: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Row {
    pub path: String,
    /// The baseline does not have this path (at this place).
    pub added: bool,
    pub baseline: Option<String>,
    /// Per target; `None` when it equals the baseline.
    pub cells: Vec<Option<Cell>>,
}

pub struct Matrix {
    /// Per target: its differences, or why it could not be read.
    pub targets: Vec<Result<KindCounts, String>>,
    /// In path order, so related fields sit together.
    pub rows: Vec<Row>,
    /// There were more rows than this can hold.
    pub truncated: bool,
    /// Ignored paths and sort rules that were not understood.
    pub rule_errors: Vec<String>,
}

/// Fails when the baseline is not valid JSON.
pub fn compare_many(baseline: &str, targets: &[Target], opts: &Options) -> Result<Matrix, String> {
    let baseline = read(baseline, opts).map_err(|e| format!("Original: {e}"))?;
    let (cmp, mut rule_errors) = Cmp::new(opts);
    rule_errors.extend(sort::rule_errors(&opts.sort_rules));
    let mut rows = Rows::new(targets.len());
    let outcomes = targets
        .iter()
        .enumerate()
        .map(|(index, target)| {
            let document = read(&target.text, opts)?;
            let changes = diff::diff(&baseline, &document, &cmp).changes;
            for change in &changes {
                rows.add(index, change, fingerprint(change, &document));
            }
            Ok(KindCounts::of(&changes))
        })
        .collect();
    rows.fill_in_from_parents();
    let mut matrix = Matrix {
        targets: outcomes,
        rows: rows.rows,
        truncated: rows.truncated,
        rule_errors,
    };
    matrix
        .rows
        .sort_by(|a, b| path_order(&a.path, &b.path).then(a.added.cmp(&b.added)));
    Ok(matrix)
}

fn read(text: &str, opts: &Options) -> Result<Node, String> {
    let mut document = parse(text, opts.lenient).map_err(|e| e.to_string())?;
    prepare(&mut document, opts, |_| {});
    Ok(document)
}

struct Rows {
    target_count: usize,
    rows: Vec<Row>,
    /// `items[0]` added in a target is not the baseline's own `items[0]`, so
    /// they get separate rows.
    at: HashMap<(bool, String), usize>,
    truncated: bool,
}

impl Rows {
    fn new(target_count: usize) -> Rows {
        Rows {
            target_count,
            rows: Vec::new(),
            at: HashMap::new(),
            truncated: false,
        }
    }

    fn add(&mut self, target: usize, change: &Change, full: Option<u64>) {
        let added = change.kind == ChangeKind::Added;
        let Some(row) = self.row_for(added, change.path()) else {
            self.truncated = true;
            return;
        };
        if row.baseline.is_none() && !added {
            row.baseline.clone_from(&change.left_value);
        }
        let text = describe(change);
        match &mut row.cells[target] {
            cell @ None => {
                *cell = Some(Cell {
                    kind: change.kind,
                    text,
                    full,
                });
            }
            // Several changes on one path (moved and reordered, say) share
            // the cell.
            Some(cell) => {
                cell.full = cell.full.or(full);
                let more = text.unwrap_or_default();
                cell.text = Some(match cell.text.take() {
                    Some(first) => format!("{first}; {more}"),
                    None => more,
                });
            }
        }
    }

    /// What happened to an object or array also counts for the rows of its
    /// properties and items, and the other way round.
    fn fill_in_from_parents(&mut self) {
        let mut found = Vec::new();
        for (child, row) in self.rows.iter().enumerate() {
            for parent in parents(&row.path) {
                let Some(&parent) = self.at.get(&(false, parent)) else {
                    continue;
                };
                for target in 0..self.target_count {
                    let (above, below) = (&self.rows[parent].cells[target], &row.cells[target]);
                    match (above, below) {
                        // It went away together with what held it.
                        (Some(above), None) if above.replaces_all() && !row.added => {
                            found.push((child, target, Cell::gone()));
                        }
                        (None, Some(_)) => found.push((parent, target, Cell::changed_inside())),
                        _ => {}
                    }
                }
            }
        }
        for (row, target, cell) in found {
            self.rows[row].cells[target].get_or_insert(cell);
        }
    }

    /// The row of a path, made on first use; `None` when there is no room.
    fn row_for(&mut self, added: bool, path: &str) -> Option<&mut Row> {
        let key = (added, path.to_string());
        let index = match self.at.get(&key) {
            Some(&index) => index,
            None if self.rows.len() >= MAX_ROWS => return None,
            None => {
                self.at.insert(key, self.rows.len());
                self.rows.push(Row {
                    path: path.to_string(),
                    added,
                    baseline: None,
                    cells: vec![None; self.target_count],
                });
                self.rows.len() - 1
            }
        };
        Some(&mut self.rows[index])
    }
}

/// Of the whole new value, when the change holds only a part of it.
fn fingerprint(change: &Change, document: &Node) -> Option<u64> {
    let is_cut = change.right_value.as_ref()?.contains('…');
    let path = change.right_path.as_deref().filter(|_| is_cut)?;
    let mut hasher = DefaultHasher::new();
    compact(find(document, path)?, usize::MAX).hash(&mut hasher);
    Some(hasher.finish())
}

/// What a target has instead of the baseline's value.
fn describe(change: &Change) -> Option<String> {
    let value = change.right_value.as_deref();
    if let (Some(value), Some(notes)) = (value, &change.invisible) {
        // It looks the same as the baseline's.
        return Some(format!("{value} ({})", notes.join("; ")));
    }
    match change.kind {
        ChangeKind::Removed => None,
        ChangeKind::Added | ChangeKind::Modified => value.map(String::from),
        ChangeKind::Reordered => value.map(|v| format!("order: {v}")),
        ChangeKind::Moved => change.right_path.as_deref().map(|path| {
            let place = if path.is_empty() { "(root)" } else { path };
            format!("moved to {place}")
        }),
        ChangeKind::Renamed => {
            let name = change.right_key.as_deref().unwrap_or_default();
            Some(match value {
                Some(v) if change.value_changed => format!("renamed to {name}: {v}"),
                _ => format!("renamed to {name}"),
            })
        }
    }
}

/// Path order that keeps `items[2]` before `items[10]`.
fn path_order(a: &str, b: &str) -> Ordering {
    let (a, b) = (parse_display(a), parse_display(b));
    for pair in a.iter().zip(&b) {
        let order = match pair {
            (OwnedSeg::Index(i), OwnedSeg::Index(j)) => i.cmp(j),
            (OwnedSeg::Key(k), OwnedSeg::Key(l)) => k.cmp(l),
            (OwnedSeg::Index(_), OwnedSeg::Key(_)) => Ordering::Less,
            (OwnedSeg::Key(_), OwnedSeg::Index(_)) => Ordering::Greater,
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(name: &str, text: &str) -> Target {
        Target {
            name: name.into(),
            text: text.into(),
        }
    }

    fn cell(kind: ChangeKind, text: &str) -> Option<Cell> {
        Some(Cell {
            kind,
            text: Some(text.into()),
            full: None,
        })
    }

    #[test]
    fn lines_up_targets() {
        let baseline = r#"{"api":"v1","timeout":30,"features":{"beta":false},"hosts":["a"]}"#;
        let targets = [
            target(
                "dev",
                r#"{"api":"v1","timeout":5,"features":{"beta":true},"hosts":["a"]}"#,
            ),
            target(
                "staging",
                r#"{"api":"v1","timeout":30,"features":{"beta":true},"hosts":["a"],"debug":true}"#,
            ),
            target(
                "prod",
                r#"{"api":"v2","timeout":30,"features":{"beta":false},"hosts":["a"]}"#,
            ),
            target("broken", "{"),
        ];
        let matrix = compare_many(baseline, &targets, &Options::default()).unwrap();
        let paths: Vec<&str> = matrix.rows.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["api", "debug", "features.beta", "timeout"]);
        let beta = &matrix.rows[2];
        let on = cell(ChangeKind::Modified, "true");
        assert_eq!(beta.baseline.as_deref(), Some("false"));
        assert_eq!(beta.cells, [on.clone(), on, None, None]);
        let debug = &matrix.rows[1];
        assert_eq!(debug.baseline, None);
        assert_eq!(
            debug.cells,
            [None, cell(ChangeKind::Added, "true"), None, None]
        );
        assert_eq!(matrix.targets[0].as_ref().unwrap().total(), 2);
        assert!(matrix.targets[3]
            .as_ref()
            .unwrap_err()
            .starts_with("Line 1"));
    }

    #[test]
    fn an_item_replaced_at_one_index_gets_two_rows() {
        let baseline = r#"[{"id":1,"p":1,"n":"a"},{"id":2,"p":2,"n":"b"}]"#;
        let other = r#"[{"id":9,"p":9,"n":"z"},{"id":2,"p":2,"n":"b"}]"#;
        let targets = [target("t", other)];
        let matrix = compare_many(baseline, &targets, &Options::default()).unwrap();
        let kinds: Vec<ChangeKind> = matrix
            .rows
            .iter()
            .map(|r| r.cells[0].as_ref().unwrap().kind)
            .collect();
        assert_eq!(kinds, [ChangeKind::Removed, ChangeKind::Added]);
        assert_eq!(matrix.rows[0].cells[0].as_ref().unwrap().text, None);
    }

    #[test]
    fn rules_that_are_not_understood_are_reported() {
        let options = Options {
            ignore_paths: vec!["a[".into()],
            sort_rules: vec![sort::SortRule {
                path: "b[".into(),
                target: sort::SortTarget::Keys,
                sort_as: sort::SortAs::Auto,
                descending: false,
            }],
            ..Options::default()
        };
        let matrix = compare_many("{}", &[], &options).unwrap();
        assert_eq!(matrix.rule_errors.len(), 2, "{:?}", matrix.rule_errors);
    }

    #[test]
    fn a_difference_that_cannot_be_seen_is_named() {
        let targets = [target("t", "{\"a\":\"x\u{200B}y\"}")];
        let matrix = compare_many(r#"{"a":"xy"}"#, &targets, &Options::default()).unwrap();
        let cell = matrix.rows[0].cells[0].as_ref().unwrap();
        assert!(cell.text.as_ref().unwrap().contains("zero"), "{cell:?}");
    }

    #[test]
    fn a_removed_parent_counts_for_what_it_held() {
        let baseline = r#"{"a":{"b":1,"c":2},"d":{"e":1}}"#;
        let targets = [
            target("gone", "{}"),
            target("inside", r#"{"a":{"b":9,"c":2},"d":{"e":2}}"#),
            target("replaced", r#"{"a":5,"d":{"e":1}}"#),
        ];
        let matrix = compare_many(baseline, &targets, &Options::default()).unwrap();
        let paths: Vec<&str> = matrix.rows.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["a", "a.b", "d", "d.e"]);
        let removed = Some(Cell::gone());
        let inside = Some(Cell::changed_inside());
        let changed = |text| cell(ChangeKind::Modified, text);
        let cells: Vec<_> = matrix.rows.into_iter().map(|row| row.cells).collect();
        assert_eq!(
            cells,
            [
                vec![removed.clone(), inside.clone(), changed("5")],
                vec![removed.clone(), changed("9"), removed.clone()],
                vec![removed.clone(), inside, None],
                vec![removed, changed("2"), None],
            ]
        );
    }

    #[test]
    fn the_baseline_has_to_be_valid() {
        let error = compare_many("nope", &[], &Options::default())
            .err()
            .unwrap();
        assert!(error.starts_with("Original:"), "{error}");
    }
}
