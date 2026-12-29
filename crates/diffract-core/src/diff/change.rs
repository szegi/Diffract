use std::collections::HashMap;

use crate::json::Span;
use crate::side::Side;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ChangeKind {
    Added,
    Removed,
    #[default]
    Modified,
    Reordered,
    /// An array item that changed position (possibly also changed inside).
    Moved,
    /// A property whose name changed.
    Renamed,
}

impl ChangeKind {
    pub const ALL: [ChangeKind; 6] = [
        ChangeKind::Added,
        ChangeKind::Removed,
        ChangeKind::Modified,
        ChangeKind::Reordered,
        ChangeKind::Moved,
        ChangeKind::Renamed,
    ];

    /// Short name used in report files.
    pub fn code(&self) -> &'static str {
        match self {
            ChangeKind::Added => "add",
            ChangeKind::Removed => "rem",
            ChangeKind::Modified => "mod",
            ChangeKind::Reordered => "ord",
            ChangeKind::Moved => "mov",
            ChangeKind::Renamed => "ren",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Change {
    pub kind: ChangeKind,
    pub type_changed: bool,
    pub left_path: Option<String>,
    pub right_path: Option<String>,
    pub left_value: Option<String>,
    pub right_value: Option<String>,
    pub left_span: Option<Span>,
    pub right_span: Option<Span>,
    pub left_type: Option<&'static str>,
    pub right_type: Option<&'static str>,
    /// Renames: the old and new property names.
    pub left_key: Option<String>,
    pub right_key: Option<String>,
    /// Moves and renames: the value changed too.
    pub value_changed: bool,
    /// "+6.5, +20%" for numbers, "+2 days 4 h" for dates.
    pub delta: Option<String>,
    /// Set when two strings differ only by invisible characters or Unicode
    /// composition; explains which.
    pub invisible: Option<Vec<String>>,
}

impl Change {
    pub fn path(&self) -> &str {
        self.left_path
            .as_deref()
            .or(self.right_path.as_deref())
            .unwrap_or("")
    }

    /// Where the change is in one document, if it is there at all.
    pub fn path_in(&self, side: Side) -> Option<&str> {
        match side {
            Side::Left => self.left_path.as_deref(),
            Side::Right => self.right_path.as_deref(),
        }
    }

    pub fn value_in(&self, side: Side) -> Option<&str> {
        match side {
            Side::Left => self.left_value.as_deref(),
            Side::Right => self.right_value.as_deref(),
        }
    }

    pub fn span_in(&self, side: Side) -> Option<Span> {
        match side {
            Side::Left => self.left_span,
            Side::Right => self.right_span,
        }
    }
}

/// How many changes there are of each kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KindCounts([usize; ChangeKind::ALL.len()]);

impl KindCounts {
    pub fn of<'c>(changes: impl IntoIterator<Item = &'c Change>) -> KindCounts {
        let mut counts = KindCounts::default();
        for change in changes {
            counts.0[change.kind as usize] += 1;
        }
        counts
    }

    pub fn get(&self, kind: ChangeKind) -> usize {
        self.0[kind as usize]
    }

    pub fn total(&self) -> usize {
        self.0.iter().sum()
    }
}

#[derive(Debug, Clone)]
pub struct PatchOp {
    pub op: &'static str,
    pub path: String,
    pub value: Option<String>,
    /// Source path of a "move".
    pub from: Option<String>,
}

impl PatchOp {
    fn new(op: &'static str, path: &str, value: Option<String>) -> PatchOp {
        PatchOp {
            op,
            path: path.to_string(),
            value,
            from: None,
        }
    }

    pub(super) fn add(path: &str, value: String) -> PatchOp {
        PatchOp::new("add", path, Some(value))
    }

    pub(super) fn remove(path: &str) -> PatchOp {
        PatchOp::new("remove", path, None)
    }

    pub(super) fn replace(path: &str, value: String) -> PatchOp {
        PatchOp::new("replace", path, Some(value))
    }

    pub(super) fn rename(from: String, path: &str) -> PatchOp {
        PatchOp {
            from: Some(from),
            ..PatchOp::new("move", path, None)
        }
    }
}

/// How to lay out the right-hand document so it lines up with the left one.
/// Keyed by display path in the right document; values are permutations of
/// the original child indices.
#[derive(Debug, Clone, Default)]
pub struct Hints {
    pub arrays: HashMap<String, Vec<usize>>,
    pub objects: HashMap<String, Vec<usize>>,
}
