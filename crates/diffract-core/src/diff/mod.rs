//! Structural comparison of two parsed documents.
//!
//! [`Cmp`] decides whether two values are equal under the options; the walk
//! goes through both documents and records every [`Change`] along with the
//! JSON Patch operations that make it.

mod array;
mod change;
mod cmp;
mod describe;
mod hash;
mod matching;
mod members;
mod moves;
mod object;
mod options;
mod renames;
mod similar;
mod tolerant;
mod unordered;
mod walk;

use std::collections::HashMap;

use crate::json::Node;
use walk::Walk;

pub use change::{Change, ChangeKind, Hints, KindCounts, PatchOp};
pub use cmp::Cmp;
pub(crate) use members::Members;
pub use options::{Display, Options};

pub struct DiffResult {
    pub changes: Vec<Change>,
    pub patch: Vec<PatchOp>,
    pub right_hints: Hints,
    /// Arrays of objects whose path differs between the documents (their
    /// parent moved or was renamed): left display path to right display path.
    pub array_paths: HashMap<String, String>,
}

pub fn diff(left: &Node, right: &Node, cmp: &Cmp) -> DiffResult {
    diff_with(left, right, cmp, None).0
}

/// How one array was compared, for the table view.
#[derive(Default)]
pub struct Recorded {
    /// Left display path of the array.
    pub path: String,
    /// Display path of the array it was compared with.
    pub right_path: Option<String>,
    pub pairs: Vec<(usize, usize)>,
}

/// Like [`diff`], also returning which items of the array at `array_path`
/// (left display path) were paired with which right items.
pub fn diff_recording(
    left: &Node,
    right: &Node,
    cmp: &Cmp,
    array_path: &str,
) -> (DiffResult, Recorded) {
    let (d, rec) = diff_with(left, right, cmp, Some(array_path.to_string()));
    (d, rec.unwrap_or_default())
}

fn diff_with(
    left: &Node,
    right: &Node,
    cmp: &Cmp,
    record: Option<String>,
) -> (DiffResult, Option<Recorded>) {
    let mut w = Walk {
        record: record.map(|path| Recorded {
            path,
            ..Default::default()
        }),
        array_paths: HashMap::new(),
        cmp,
        ls: Vec::new(),
        rs: Vec::new(),
        lpath: String::new(),
        rpath: String::new(),
        ptr: String::new(),
        changes: Vec::new(),
        patch: Vec::new(),
        hints: Hints::default(),
    };
    w.node(left, right, left.span, right.span);
    (
        DiffResult {
            changes: w.changes,
            patch: w.patch,
            right_hints: w.hints,
            array_paths: w.array_paths,
        },
        w.record,
    )
}
