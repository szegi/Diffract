//! A small, position-aware JSON parser.
//!
//! Every node remembers where it came from in the original text, so the UI can
//! select the exact source of a difference in both documents.

use std::cmp::Ordering;

mod parser;
#[cfg(test)]
mod tests;
mod write;

pub use parser::{parse, unescape, ParseError, ParseOptions, MAX_DEPTH};
pub use write::{compact, quote, raw_json, write_string};

/// Location of a node in the source text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Span {
    /// Byte offset of the first character.
    pub start: u32,
    /// Byte offset just past the last character.
    pub end: u32,
    /// 1-based line of the first character.
    pub line: u32,
}

#[derive(Debug, Clone)]
pub struct Number {
    pub raw: String,
    pub value: f64,
}

#[derive(Debug, Clone)]
pub struct Member {
    pub key: String,
    pub key_span: Span,
    pub node: Node,
}

#[derive(Debug, Clone)]
pub enum Value {
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    Array(Vec<Node>),
    Object(Vec<Member>),
}

#[derive(Debug, Clone)]
pub struct Node {
    pub value: Value,
    pub span: Span,
    /// Set when this node was decoded from a string (embedded JSON, JWT,
    /// base64); holds the original string.
    pub decoded: Option<Box<crate::decode::Decoded>>,
}

/// A number reduced to sign, significant digits and exponent, so that equal
/// decimals compare equal however they are written (`1`, `1.0`, `1e0`) and
/// different ones never do, even beyond the precision of `f64`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decimal {
    pub negative: bool,
    /// Without leading or trailing zeros; empty for zero.
    pub digits: Vec<u8>,
    /// The value is `digits` × 10^`exp`.
    pub exp: i64,
}

impl Ord for Decimal {
    fn cmp(&self, other: &Decimal) -> Ordering {
        let sign = |d: &Decimal| match (d.digits.is_empty(), d.negative) {
            (true, _) => 0,
            (false, true) => -1,
            (false, false) => 1,
        };
        // Digits before the point, which decide unless they are as many.
        let magnitude = |d: &Decimal| d.exp.saturating_add(d.digits.len() as i64);
        sign(self).cmp(&sign(other)).then_with(|| {
            let sizes = magnitude(self).cmp(&magnitude(other));
            let order = sizes.then_with(|| self.digits.cmp(&other.digits));
            if self.negative {
                order.reverse()
            } else {
                order
            }
        })
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Decimal) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Number {
    /// The exact value of a whole number with up to 37 digits.
    pub fn integer(&self) -> Option<i128> {
        let Decimal {
            negative,
            digits,
            exp,
        } = self.decimal();
        let zeros = u32::try_from(exp).ok()?;
        if digits.len() + zeros as usize > 37 {
            return None;
        }
        let value = digits
            .iter()
            .fold(0, |value, digit| value * 10 + i128::from(digit - b'0'));
        let value = value * 10i128.pow(zeros);
        Some(if negative { -value } else { value })
    }

    pub fn decimal(&self) -> Decimal {
        let b = self.raw.as_bytes();
        let negative = b.first() == Some(&b'-');
        let mut digits = Vec::with_capacity(b.len());
        let mut exp = 0i64;
        let mut fraction = false;
        let mut i = negative as usize;
        while i < b.len() {
            match b[i] {
                b'.' => fraction = true,
                b'e' | b'E' => {
                    let t = self.raw[i + 1..].trim_start_matches('+');
                    let e = t.parse::<i64>().unwrap_or(if t.starts_with('-') {
                        i64::MIN / 4
                    } else {
                        i64::MAX / 4
                    });
                    exp = exp.saturating_add(e.clamp(i64::MIN / 4, i64::MAX / 4));
                    break;
                }
                c => {
                    if !(digits.is_empty() && c == b'0') {
                        digits.push(c);
                    }
                    if fraction {
                        exp -= 1;
                    }
                }
            }
            i += 1;
        }
        while digits.last() == Some(&b'0') {
            digits.pop();
            exp = exp.saturating_add(1);
        }
        if digits.is_empty() {
            return Decimal {
                negative: false,
                digits,
                exp: 0,
            };
        }
        Decimal {
            negative,
            digits,
            exp,
        }
    }

    /// Exactly the same number, regardless of notation.
    pub fn same(&self, other: &Number) -> bool {
        self.raw == other.raw || (self.value == other.value && self.decimal() == other.decimal())
    }
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        }
    }
}
