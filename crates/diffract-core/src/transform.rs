//! Formatting, minifying and sorting one document, and patch output.

use std::fmt::Write as _;

use crate::json::{self, quote, ParseError};
use crate::{diff, parse, render, sort, Options};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transform {
    Format,
    /// Everything on one line.
    Minify,
    /// Apply the sort rules, then format.
    Sort,
}

/// Rewrite a document's text.
pub fn transform(text: &str, how: Transform, opts: &Options) -> Result<String, ParseError> {
    let mut document = parse(text, opts.lenient)?;
    if how == Transform::Minify {
        return Ok(json::compact(&document, usize::MAX));
    }
    if how == Transform::Sort {
        sort::apply(&mut document, &opts.sort_rules);
    }
    Ok(render::format(&document, opts.indent, opts.sort_keys))
}

/// JSON Patch (RFC 6902) as pretty text.
pub fn patch_to_string(patch: &[diff::PatchOp]) -> String {
    if patch.is_empty() {
        return "[]".into();
    }
    let mut s = String::from("[\n");
    for (i, op) in patch.iter().enumerate() {
        let _ = write!(s, "  {{ \"op\": \"{}\"", op.op);
        if let Some(from) = &op.from {
            let _ = write!(s, ", \"from\": {}", quote(from));
        }
        let _ = write!(s, ", \"path\": {}", quote(&op.path));
        if let Some(value) = &op.value {
            let _ = write!(s, ", \"value\": {value}");
        }
        s.push_str(if i + 1 < patch.len() { " },\n" } else { " }\n" });
    }
    s.push(']');
    s
}
