//! Values, types and deltas as shown in the list of changes.

use crate::json::{compact, quote, Node, Value};

/// The type of a node in the real document (decoded content is a string).
pub(super) fn real_type(n: &Node) -> &'static str {
    if n.decoded.is_some() {
        "string"
    } else {
        n.value.type_name()
    }
}

/// Delta and invisible-character notes for a changed scalar.
pub(super) fn describe_change(l: &Node, r: &Node) -> (Option<String>, Option<Vec<String>>) {
    match (&l.value, &r.value) {
        (Value::Number(a), Value::Number(b)) => (crate::text::number_delta(a.value, b.value), None),
        (Value::String(a), Value::String(b)) => {
            if let Some(notes) = crate::text::invisible_report(a, b) {
                return (None, Some(notes));
            }
            match (crate::sort::parse_date(a), crate::sort::parse_date(b)) {
                (Some(x), Some(y)) => (crate::text::duration_delta(x, y), None),
                _ => (None, None),
            }
        }
        _ => (None, None),
    }
}

/// Values for display. Long texts are shown from just before the place where
/// they start to differ.
pub(super) fn previews(l: &Node, r: &Node, limit: usize) -> (String, String) {
    if let (Value::String(a), Value::String(b)) = (&l.value, &r.value) {
        if a.len().max(b.len()) > limit {
            let (a, b) = (quote(a), quote(b));
            let common: usize = a
                .chars()
                .zip(b.chars())
                .take_while(|(x, y)| x == y)
                .map(|(x, _)| x.len_utf8())
                .sum();
            if common > limit / 2 {
                let mut from = common - limit / 5;
                while !a.is_char_boundary(from) {
                    from -= 1;
                }
                return (
                    format!("…{}", clip(a[from..].to_string(), limit)),
                    format!("…{}", clip(b[from..].to_string(), limit)),
                );
            }
        }
    }
    (compact(l, limit), compact(r, limit))
}

pub(super) fn clip(s: String, limit: usize) -> String {
    if s.len() <= limit {
        return s;
    }
    let mut cut = limit;
    while !s.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}…", &s[..cut])
}
