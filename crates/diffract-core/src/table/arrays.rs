//! Finding arrays worth showing.

use std::collections::{HashMap, HashSet};

use super::ArrayId;
use crate::json::{Node, Value};
use crate::path::{push_display, Seg};
use crate::side::{Side, Sides};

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
}

fn has_objects(items: &[Node]) -> bool {
    items.iter().any(|n| matches!(n.value, Value::Object(_)))
}

fn collect(n: &Node, path: &mut String, out: &mut Vec<(String, usize)>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    match &n.value {
        Value::Array(items) => {
            if has_objects(items) {
                out.push((path.clone(), items.len()));
            }
            for (i, it) in items.iter().enumerate() {
                let k = path.len();
                push_display(path, Seg::Index(i));
                collect(it, path, out, limit);
                path.truncate(k);
            }
        }
        Value::Object(members) => {
            for m in members {
                let k = path.len();
                push_display(path, Seg::Key(&m.key));
                collect(&m.node, path, out, limit);
                path.truncate(k);
            }
        }
        _ => {}
    }
}

/// Arrays that hold objects, in either document (largest first). `moved`
/// maps left paths to right paths where they differ.
pub fn arrays(
    trees: &Sides<Node>,
    moved: &HashMap<String, String>,
    limit: usize,
) -> Vec<ArrayInfo> {
    let (left, right) = (&trees.left, &trees.right);
    let mut l = Vec::new();
    let mut r = Vec::new();
    collect(left, &mut String::new(), &mut l, limit);
    collect(right, &mut String::new(), &mut r, limit);
    let count = |root: &Node, p: &str| match crate::path::find(root, p).map(|n| &n.value) {
        Some(Value::Array(a)) => Some(a.len()),
        _ => None,
    };
    let taken: HashSet<&str> = moved.values().map(|s| s.as_str()).collect();
    let mut used: HashSet<String> = HashSet::new();
    let mut out: Vec<ArrayInfo> = Vec::new();
    for (p, n) in l {
        let rp = match moved.get(&p) {
            Some(rp) => Some(rp.clone()),
            None if taken.contains(p.as_str()) => None,
            None => Some(p.clone()),
        };
        let found = rp.and_then(|rp| count(right, &rp).map(|c| (rp, c)));
        if let Some((rp, _)) = &found {
            used.insert(rp.clone());
        }
        let (right_path, right) = found.unzip();
        out.push(ArrayInfo {
            left_path: Some(p),
            right_path,
            left: Some(n),
            right,
        });
    }
    for (p, n) in r {
        // A counterpart may exist on the left without holding any objects.
        if !used.contains(&p) && !taken.contains(p.as_str()) {
            let left_n = if moved.contains_key(&p) {
                None
            } else {
                count(left, &p)
            };
            out.push(ArrayInfo {
                left_path: left_n.map(|_| p.clone()),
                right_path: Some(p),
                left: left_n,
                right: Some(n),
            });
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.left.unwrap_or(0).max(a.right.unwrap_or(0))));
    out
}
