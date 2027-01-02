//! Paths into a JSON document, and patterns that match them.
//!
//! Display form follows the familiar JavaScript accessor style:
//! `address.city`, `items[2].name`, `["key with.dots"]`.

mod pattern;

pub use pattern::{IgnoreSet, Pattern};

use crate::json::{Node, Value};

/// One step into an object or array.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seg<'a> {
    Key(&'a str),
    Index(usize),
}

pub fn is_identifier(key: &str) -> bool {
    // A bare `$` would read as the document root.
    if key == "$" {
        return false;
    }
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_alphabetic() || c == '_' || c == '$' => {}
        _ => return false,
    }
    chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$' || c == '-')
}

/// Append one segment to a display path held in `buf`.
pub fn push_display(buf: &mut String, seg: Seg) {
    match seg {
        Seg::Key(k) => {
            if is_identifier(k) {
                if !buf.is_empty() {
                    buf.push('.');
                }
                buf.push_str(k);
            } else {
                buf.push('[');
                crate::json::write_string(buf, k);
                buf.push(']');
            }
        }
        Seg::Index(i) => {
            buf.push('[');
            buf.push_str(&i.to_string());
            buf.push(']');
        }
    }
}

pub fn display(segs: &[Seg]) -> String {
    let mut s = String::new();
    for seg in segs {
        push_display(&mut s, *seg);
    }
    s
}

/// Escape one JSON Pointer token (RFC 6901).
pub fn pointer_token(s: &str) -> String {
    s.replace('~', "~0").replace('/', "~1")
}

/// A segment of a parsed display path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnedSeg {
    Key(String),
    Index(usize),
}

impl OwnedSeg {
    pub fn as_seg(&self) -> Seg<'_> {
        match self {
            OwnedSeg::Key(k) => Seg::Key(k),
            OwnedSeg::Index(i) => Seg::Index(*i),
        }
    }
}

/// Parse a display path (`a.b[2]["c.d"]`) back into segments.
pub fn parse_display(path: &str) -> Vec<OwnedSeg> {
    let mut segs = Vec::new();
    let mut rest = path;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('.') {
            rest = after;
        } else if let Some(after) = rest.strip_prefix("[\"") {
            let end = closing_quote(after);
            let raw = &after[..end];
            let key = crate::json::unescape(raw).unwrap_or_else(|| raw.to_string());
            segs.push(OwnedSeg::Key(key));
            rest = after.get(end + 2..).unwrap_or(""); // past `"]`
        } else if let Some(after) = rest.strip_prefix('[') {
            let (index, after) = after.split_once(']').unwrap_or((after, ""));
            segs.extend(index.parse().ok().map(OwnedSeg::Index));
            rest = after;
        } else {
            let end = rest.find(['.', '[']).unwrap_or(rest.len());
            segs.push(OwnedSeg::Key(rest[..end].to_string()));
            rest = &rest[end..];
        }
    }
    segs
}

/// Where the first quote that is not escaped is, or the end of the text.
fn closing_quote(text: &str) -> usize {
    let mut escaped = false;
    text.bytes()
        .position(|b| {
            let found = b == b'"' && !escaped;
            escaped = b == b'\\' && !escaped;
            found
        })
        .unwrap_or(text.len())
}

/// Replace every array index in a display path with `[*]`, so all items of
/// an array share one path: `items[3].price` becomes `items[*].price`.
pub fn generalize(p: &str) -> String {
    let mut out = String::with_capacity(p.len());
    for seg in parse_display(p) {
        match seg {
            OwnedSeg::Key(k) => push_display(&mut out, Seg::Key(&k)),
            OwnedSeg::Index(_) => out.push_str("[*]"),
        }
    }
    out
}

/// The paths of everything that holds the node at a display path, from the
/// root on.
pub fn parents(path: &str) -> Vec<String> {
    let mut parents = Vec::new();
    let mut parent = String::new();
    for seg in parse_display(path) {
        let next = {
            let mut next = parent.clone();
            push_display(&mut next, seg.as_seg());
            next
        };
        parents.push(std::mem::replace(&mut parent, next));
    }
    parents
}

/// The node at a display path, if it exists.
pub fn find<'n>(root: &'n Node, p: &str) -> Option<&'n Node> {
    let mut cur = root;
    for seg in parse_display(p) {
        cur = match (&cur.value, seg) {
            (Value::Object(m), OwnedSeg::Key(k)) => &m.iter().rev().find(|x| x.key == k)?.node,
            (Value::Array(a), OwnedSeg::Index(i)) => a.get(i)?,
            _ => return None,
        };
    }
    Some(cur)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_paths() {
        assert_eq!(
            display(&[Seg::Key("address"), Seg::Key("city")]),
            "address.city"
        );
        assert_eq!(display(&[Seg::Key("hobbies"), Seg::Index(2)]), "hobbies[2]");
        assert_eq!(
            display(&[Seg::Key("a.b"), Seg::Key("c d")]),
            r#"["a.b"]["c d"]"#
        );
        assert_eq!(display(&[Seg::Index(0), Seg::Key("x")]), "[0].x");
    }

    #[test]
    fn parse_and_generalize() {
        let p = r#"orders[12].lines[0]["unit.price"].x"#;
        assert_eq!(
            parse_display(p),
            vec![
                OwnedSeg::Key("orders".into()),
                OwnedSeg::Index(12),
                OwnedSeg::Key("lines".into()),
                OwnedSeg::Index(0),
                OwnedSeg::Key("unit.price".into()),
                OwnedSeg::Key("x".into()),
            ]
        );
        assert_eq!(generalize(p), r#"orders[*].lines[*]["unit.price"].x"#);
        assert_eq!(generalize("[3]"), "[*]");
        assert_eq!(generalize(r#"["a[1]"]"#), r#"["a[1]"]"#);
        assert_eq!(generalize(""), "");
    }
}
