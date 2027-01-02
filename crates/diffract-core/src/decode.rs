//! Decoding of structured data hidden inside strings: embedded JSON,
//! JSON Web Tokens and base64 (text or JSON).

use crate::json::{parse, Member, Node, ParseOptions, Span, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeKind {
    Json,
    Jwt,
    Base64,
    Base64Json,
}

impl DecodeKind {
    pub fn code(&self) -> u8 {
        match self {
            DecodeKind::Json => 1,
            DecodeKind::Jwt => 2,
            DecodeKind::Base64 => 3,
            DecodeKind::Base64Json => 4,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Decoded {
    pub kind: DecodeKind,
    /// The string as it appears in the document.
    pub original: String,
}

const MAX_NESTING: usize = 4;

/// Replace strings that hold JSON, a JWT or base64 with their decoded
/// content, everywhere in the tree (including inside decoded content).
pub fn decode_tree(n: &mut Node) {
    decode_at(n, 0);
}

fn decode_at(n: &mut Node, depth: usize) {
    match &mut n.value {
        Value::Array(items) => items.iter_mut().for_each(|it| decode_at(it, depth)),
        Value::Object(members) => members
            .iter_mut()
            .for_each(|m| decode_at(&mut m.node, depth)),
        Value::String(s) if depth < MAX_NESTING => {
            if let Some((value, kind)) = try_decode(s) {
                let original = std::mem::take(s);
                let mut node = Node {
                    value,
                    span: n.span,
                    decoded: Some(Box::new(Decoded { kind, original })),
                };
                respan(&mut node, n.span);
                decode_at(&mut node, depth + 1);
                *n = node;
            }
        }
        _ => {}
    }
}

/// Decoded content has no place in the source text; point it all at the
/// string it came from so the editors highlight that.
fn respan(n: &mut Node, span: Span) {
    n.span = span;
    match &mut n.value {
        Value::Array(items) => items.iter_mut().for_each(|it| respan(it, span)),
        Value::Object(members) => members.iter_mut().for_each(|m| {
            m.key_span = span;
            respan(&mut m.node, span)
        }),
        _ => {}
    }
}

fn container(text: &str) -> Option<Value> {
    let t = text.trim();
    let ok = (t.starts_with('{') && t.ends_with('}')) || (t.starts_with('[') && t.ends_with(']'));
    if !ok || t.len() < 2 {
        return None;
    }
    let node = parse(t, ParseOptions::default()).ok()?;
    match &node.value {
        Value::Object(m) if !m.is_empty() => Some(node.value),
        Value::Array(a) if !a.is_empty() => Some(node.value),
        _ => None,
    }
}

pub fn try_decode(s: &str) -> Option<(Value, DecodeKind)> {
    if let Some(v) = container(s) {
        return Some((v, DecodeKind::Json));
    }
    if let Some(v) = jwt(s) {
        return Some((v, DecodeKind::Jwt));
    }
    let t = s.trim();
    if t.len() >= 16 && !t.contains(' ') {
        if let Some(text) = base64_text(t) {
            if let Some(v) = container(&text) {
                return Some((v, DecodeKind::Base64Json));
            }
            return Some((Value::String(text), DecodeKind::Base64));
        }
    }
    None
}

fn jwt(s: &str) -> Option<Value> {
    let t = s.trim();
    let (bearer, t) = match t.strip_prefix("Bearer ") {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    let parts: Vec<&str> = t.split('.').collect();
    if parts.len() != 3 || parts[0].len() < 10 || parts[1].is_empty() {
        return None;
    }
    let header_text = String::from_utf8(base64_decode(parts[0])?).ok()?;
    let header = container(&header_text)?;
    let Value::Object(hm) = &header else {
        return None;
    };
    if !hm.iter().any(|m| m.key == "alg" || m.key == "typ") {
        return None;
    }
    let payload_text = String::from_utf8(base64_decode(parts[1])?).ok()?;
    let payload = container(&payload_text).unwrap_or(Value::String(payload_text));
    let node = |value| Node {
        value,
        span: Span::default(),
        decoded: None,
    };
    let member = |key: &str, value| Member {
        key: key.into(),
        key_span: Span::default(),
        node: node(value),
    };
    let mut out = Vec::new();
    if bearer {
        out.push(member("scheme", Value::String("Bearer".into())));
    }
    out.push(member("header", header));
    out.push(member("payload", payload));
    out.push(member("signature", Value::String(parts[2].to_string())));
    Some(Value::Object(out))
}

/// Base64 (standard or URL-safe, padding optional) that decodes to
/// readable UTF-8 text.
fn base64_text(s: &str) -> Option<String> {
    if s.len() % 4 == 1 {
        return None;
    }
    let bytes = base64_decode(s)?;
    if bytes.len() < 8 {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    let total = text.chars().count();
    let readable = text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .filter(|c| *c != '\u{FFFD}')
        .count();
    let letters = text
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || c.is_ascii_punctuation())
        .count();
    if readable == total && letters * 10 >= total * 9 {
        Some(text)
    } else {
        None
    }
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
    let mut padding = false;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => {
                padding = true;
                continue;
            }
            _ => return None,
        };
        if padding {
            return None; // data after padding
        }
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    // Nothing that encodes writes bits which belong to no byte. Two texts that
    // differ in them only would look equal.
    (buf == 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::compact;

    #[test]
    fn bits_that_belong_to_no_byte_are_not_ignored() {
        assert_eq!(base64_decode("QQ==").as_deref(), Some(&b"A"[..]));
        assert_eq!(base64_decode("QR=="), None);
    }

    fn dec(s: &str) -> Option<(String, DecodeKind)> {
        try_decode(s).map(|(v, k)| {
            (
                compact(
                    &Node {
                        value: v,
                        span: Span::default(),
                        decoded: None,
                    },
                    1000,
                ),
                k,
            )
        })
    }

    #[test]
    fn detects_embedded_content() {
        assert_eq!(
            dec(r#"{"a": [1, 2]}"#).unwrap(),
            (r#"{"a":[1,2]}"#.into(), DecodeKind::Json)
        );
        assert!(dec("{}").is_none());
        assert!(dec("[not json]").is_none());
        // base64 of {"user":"maja","id":7}
        assert_eq!(
            dec("eyJ1c2VyIjoibWFqYSIsImlkIjo3fQ==").unwrap().1,
            DecodeKind::Base64Json
        );
        // base64 of "hello from Kraków"
        assert_eq!(
            dec("aGVsbG8gZnJvbSBLcmFrw7N3").unwrap(),
            ("\"hello from Kraków\"".into(), DecodeKind::Base64)
        );
        // A JWT.
        let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkpvaG4gRG9lIiwiaWF0IjoxNTE2MjM5MDIyfQ.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";
        let (v, k) = dec(jwt).unwrap();
        assert_eq!(k, DecodeKind::Jwt);
        assert!(
            v.contains(r#""payload":{"sub":"1234567890","name":"John Doe""#),
            "{}",
            v
        );
        // Things that must stay strings.
        for s in [
            "deadbeefdeadbeefdeadbeef",
            "ORD-20931",
            "2026-11-28T09:14:02Z",
            "SomeIdentifierName",
            "550e8400-e29b-41d4-a716-446655440000",
            "abcdefghijklmnopqrstuvwx",
        ] {
            assert!(dec(s).is_none(), "{} was decoded as {:?}", s, dec(s));
        }
    }

    #[test]
    fn decodes_nested_and_respans() {
        let mut n = parse(
            r#"{"body":"{\"msg\":\"{\\\"deep\\\":true}\"}"}"#,
            ParseOptions::default(),
        )
        .unwrap();
        decode_tree(&mut n);
        assert_eq!(compact(&n, 1000), r#"{"body":{"msg":{"deep":true}}}"#);
        if let Value::Object(m) = &n.value {
            let body = &m[0].node;
            assert_eq!(body.decoded.as_ref().unwrap().kind, DecodeKind::Json);
            if let Value::Object(inner) = &body.value {
                assert_eq!(inner[0].node.span, body.span);
            }
        }
    }
}
