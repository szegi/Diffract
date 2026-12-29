use std::fmt::Write as _;

use super::parser::SURROGATE_BASE;
use super::{Node, Value};

pub fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c if (c as u32) >= SURROGATE_BASE => {
                let _ = write!(out, "\\u{:04x}", c as u32 - SURROGATE_BASE + 0xD800);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn quote(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    write_string(&mut o, s);
    o
}

/// Compact serialization. Stops early once `limit` bytes are exceeded
/// (the result is then marked with a trailing ellipsis).
pub fn compact(node: &Node, limit: usize) -> String {
    let mut out = String::new();
    let complete = compact_into(&mut out, node, limit);
    if !complete {
        // Truncate on a char boundary.
        let mut cut = limit.min(out.len());
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push('…');
    }
    out
}

fn compact_into(out: &mut String, node: &Node, limit: usize) -> bool {
    if out.len() > limit {
        return false;
    }
    match &node.value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.raw),
        Value::String(s) => write_string(out, s),
        Value::Array(items) => {
            out.push('[');
            for (i, it) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if !compact_into(out, it, limit) {
                    return false;
                }
            }
            out.push(']');
        }
        Value::Object(members) => {
            out.push('{');
            for (i, m) in members.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(out, &m.key);
                out.push(':');
                if !compact_into(out, &m.node, limit) {
                    return false;
                }
            }
            out.push('}');
        }
    }
    out.len() <= limit
}

/// Compact serialization of the document as written: strings that were
/// decoded (embedded JSON, JWT, base64) are written back as strings.
pub fn raw_json(node: &Node) -> String {
    let mut out = String::new();
    raw_into(&mut out, node);
    out
}

fn raw_into(out: &mut String, node: &Node) {
    if let Some(d) = &node.decoded {
        write_string(out, &d.original);
        return;
    }
    match &node.value {
        Value::Array(items) => {
            out.push('[');
            for (i, it) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                raw_into(out, it);
            }
            out.push(']');
        }
        Value::Object(members) => {
            out.push('{');
            for (i, m) in members.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(out, &m.key);
                out.push(':');
                raw_into(out, &m.node);
            }
            out.push('}');
        }
        _ => {
            compact_into(out, node, usize::MAX);
        }
    }
}
