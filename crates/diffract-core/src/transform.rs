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
    Ok(render::format(
        &document,
        opts.display.indent,
        opts.display.sort_keys,
    ))
}

/// Whether a document that is valid, apart from being lenient, has comments.
/// [`transform`] drops them.
pub fn has_comments(text: &str) -> bool {
    let mut bytes = text.bytes();
    let mut is_in_string = false;
    while let Some(byte) = bytes.next() {
        match byte {
            b'"' => is_in_string = !is_in_string,
            b'\\' if is_in_string => {
                bytes.next();
            }
            b'/' if !is_in_string => return true,
            _ => {}
        }
    }
    false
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_comments_outside_of_strings() {
        for text in ["[1] // one", "/* a */ {}", r#"{"a\\": /* b */ 1}"#] {
            assert!(has_comments(text), "{text}");
        }
        for text in [r#"{"a": "http://b"}"#, r#"["\"// no", "/*"]"#, "[1]"] {
            assert!(!has_comments(text), "{text}");
        }
    }
}
