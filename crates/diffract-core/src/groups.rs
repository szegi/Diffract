//! Differences that repeat across the items of an array, so that "price
//! changed in 412 of 1,000 items" is one entry and not 412.

use std::collections::HashMap;

use crate::diff::{Change, ChangeKind};
use crate::json::{Node, Value};
use crate::path::{generalize, push_display, Seg};
use crate::side::Sides;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GroupId(usize);

pub struct Group {
    /// Path of the differences with `[*]` for every array index.
    pub path: String,
    /// How many items the array has in each document (all arrays with the
    /// same general path together).
    pub items: Sides<usize>,
}

impl Group {
    /// The part of the path that leads to the items.
    pub fn container(&self) -> &str {
        container(&self.path).unwrap_or("")
    }

    /// The differences are about whole items, not about something in them.
    pub fn is_whole_item(&self) -> bool {
        self.container() == self.path
    }

    /// What the items are called: the name of the array.
    pub fn noun(&self) -> &str {
        let array = self.container().trim_end_matches("[*]");
        let name = match array.strip_suffix("\"]") {
            Some(quoted) => quoted.rsplit("[\"").next(),
            None => array.rsplit(['.', '[', ']']).next(),
        };
        name.filter(|n| !n.is_empty()).unwrap_or("items")
    }
}

/// Changes with equal keys belong together.
#[derive(PartialEq, Eq, Hash)]
struct Key {
    kind: ChangeKind,
    path: String,
    became: Option<(Option<&'static str>, Option<&'static str>)>,
    renamed_to: Option<String>,
    invisible: bool,
}

pub struct Groups {
    groups: Vec<Group>,
    /// Per change: the group it is in. Changes outside arrays have none.
    of: Vec<Option<GroupId>>,
}

impl Groups {
    pub(crate) fn find(changes: &[Change], trees: &Sides<Node>) -> Groups {
        let mut ids: HashMap<Key, GroupId> = HashMap::new();
        let mut groups: Vec<Group> = Vec::new();
        let of = changes
            .iter()
            .map(|change| {
                let path = generalize(change.path());
                container(&path)?;
                let key = Key {
                    kind: change.kind,
                    path: path.clone(),
                    became: change
                        .type_changed
                        .then_some((change.left_type, change.right_type)),
                    renamed_to: change
                        .right_key
                        .clone()
                        .filter(|_| change.kind == ChangeKind::Renamed),
                    invisible: change.invisible.is_some(),
                };
                Some(*ids.entry(key).or_insert_with(|| {
                    let items = Sides::default();
                    groups.push(Group { path, items });
                    GroupId(groups.len() - 1)
                }))
            })
            .collect();
        count_items(&mut groups, trees);
        Groups { groups, of }
    }

    pub fn of(&self, change: usize) -> Option<GroupId> {
        self.of.get(change).copied().flatten()
    }

    pub fn get(&self, id: GroupId) -> &Group {
        &self.groups[id.0]
    }
}

/// `items[*].lines[*].price` is about the items of `items[*].lines[*]`.
fn container(path: &str) -> Option<&str> {
    // Not a "[*]" inside the name of a property, which is in quotes.
    let (mut end, mut is_quoted, mut is_escaped) = (None, false, false);
    for (at, c) in path.char_indices() {
        match c {
            _ if is_escaped => is_escaped = false,
            '\\' if is_quoted => is_escaped = true,
            '"' => is_quoted = !is_quoted,
            '[' if !is_quoted && path[at..].starts_with("[*]") => end = Some(at + 3),
            _ => {}
        }
    }
    end.map(|end| &path[..end])
}

fn count_items(groups: &mut [Group], trees: &Sides<Node>) {
    let mut wanted: HashMap<String, Sides<usize>> = HashMap::new();
    for group in groups.iter() {
        wanted.entry(group.container().to_string()).or_default();
    }
    if wanted.is_empty() {
        return;
    }
    walk(&trees.left, &mut String::new(), &mut |path| {
        if let Some(n) = wanted.get_mut(path) {
            n.left += 1;
        }
    });
    walk(&trees.right, &mut String::new(), &mut |path| {
        if let Some(n) = wanted.get_mut(path) {
            n.right += 1;
        }
    });
    for group in groups {
        group.items = wanted[group.container()];
    }
}

/// Visit every node with its general path.
fn walk(n: &Node, path: &mut String, visit: &mut impl FnMut(&str)) {
    visit(path);
    let parent = path.len();
    match &n.value {
        Value::Array(items) => {
            path.push_str("[*]");
            for item in items {
                walk(item, path, visit);
            }
            path.truncate(parent);
        }
        Value::Object(members) => {
            for m in members {
                push_display(path, Seg::Key(&m.key));
                walk(&m.node, path, visit);
                path.truncate(parent);
            }
        }
        _ => {}
    }
}
