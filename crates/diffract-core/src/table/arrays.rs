//! Finding arrays worth showing.

use std::collections::{HashMap, HashSet};

use super::ArrayId;
use crate::diff::Members;
use crate::json::{Node, Value};
use crate::path::{push_display, Seg};
use crate::side::{Side, Sides};
use crate::sort::natural_cmp;

pub struct ArrayInfo {
    pub left_path: Option<String>,
    /// The array it is compared with; its path differs when a parent moved
    /// or was renamed.
    pub right_path: Option<String>,
    pub left: Option<usize>,
    pub right: Option<usize>,
}

impl ArrayInfo {
    pub fn id(&self) -> ArrayId {
        let (side, path) = match (&self.left_path, &self.right_path) {
            (Some(path), _) => (Side::Left, path.clone()),
            (None, path) => (Side::Right, path.clone().unwrap_or_default()),
        };
        ArrayId { side, path }
    }

    fn path(&self) -> &str {
        let path = self.left_path.as_deref().or(self.right_path.as_deref());
        path.unwrap_or_default()
    }
}

fn has_objects(items: &[Node]) -> bool {
    items.iter().any(|n| matches!(n.value, Value::Object(_)))
}

/// Every array of objects, with its number of items.
fn collect(n: &Node, path: &mut String, out: &mut HashMap<String, usize>) {
    match &n.value {
        Value::Array(items) => {
            if has_objects(items) {
                out.insert(path.clone(), items.len());
            }
            for (i, it) in items.iter().enumerate() {
                let k = path.len();
                push_display(path, Seg::Index(i));
                collect(it, path, out);
                path.truncate(k);
            }
        }
        Value::Object(members) => {
            // Of a repeated name, only the last one counts.
            for (_, m) in Members::new(members).iter() {
                let k = path.len();
                push_display(path, Seg::Key(&m.key));
                collect(&m.node, path, out);
                path.truncate(k);
            }
        }
        _ => {}
    }
}

/// Arrays that hold objects, in either document, and how many there are.
pub struct Arrays {
    /// The largest ones, largest first.
    pub listed: Vec<ArrayInfo>,
    pub total: usize,
}

/// Find the arrays to list, at most `limit`. `moved` maps left paths to right
/// paths where they differ.
pub fn arrays(trees: &Sides<Node>, moved: &HashMap<String, String>, limit: usize) -> Arrays {
    let sizes = Sides::from_fn(|side| {
        let mut sizes = HashMap::new();
        collect(&trees[side], &mut String::new(), &mut sizes);
        sizes
    });
    let taken: HashSet<&str> = moved.values().map(String::as_str).collect();
    let mut found: Vec<ArrayInfo> = Vec::new();
    let mut used: HashSet<&str> = HashSet::new();
    for (path, size) in &sizes.left {
        let right_path = match moved.get(path) {
            Some(other) => Some(other),
            None if taken.contains(path.as_str()) => None,
            None => Some(path),
        };
        used.extend(right_path.map(String::as_str));
        found.push(ArrayInfo {
            left_path: Some(path.clone()),
            right: right_path.and_then(|path| sizes.right.get(path).copied()),
            right_path: right_path.cloned(),
            left: Some(*size),
        });
    }
    for (path, size) in &sizes.right {
        if !used.contains(path.as_str()) && !taken.contains(path.as_str()) {
            found.push(ArrayInfo {
                left_path: (!moved.contains_key(path)).then(|| path.clone()),
                right_path: Some(path.clone()),
                left: None,
                right: Some(*size),
            });
        }
    }
    let total = found.len();
    let size = |info: &ArrayInfo| info.left.max(info.right);
    let in_order = |a: &ArrayInfo, b: &ArrayInfo| {
        let sizes = size(b).cmp(&size(a));
        sizes.then_with(|| natural_cmp(a.path(), b.path()))
    };
    if found.len() > limit {
        found.select_nth_unstable_by(limit, in_order);
        found.truncate(limit);
    }
    found.sort_by(in_order);
    for info in &mut found {
        // A counterpart may exist without holding any objects.
        find_size(&trees.left, &mut info.left_path, &mut info.left);
        find_size(&trees.right, &mut info.right_path, &mut info.right);
    }
    Arrays {
        listed: found,
        total,
    }
}

/// Look up how long an array is, or forget its path when there is none.
fn find_size(root: &Node, path: &mut Option<String>, size: &mut Option<usize>) {
    if size.is_some() {
        return;
    }
    let found = path
        .as_deref()
        .and_then(|path| crate::path::find(root, path));
    *size = match found.map(|node| &node.value) {
        Some(Value::Array(items)) => Some(items.len()),
        _ => None,
    };
    if size.is_none() {
        *path = None;
    }
}
