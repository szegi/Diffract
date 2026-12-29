//! The key that identifies a record.

use crate::diff::Cmp;
use crate::json::{raw_json, Decimal, Node, Value};

pub(super) fn lookup<'n>(n: &'n Node, field: &str) -> Option<&'n Node> {
    if let Value::Object(m) = &n.value {
        if let Some(x) = m.iter().rev().find(|x| x.key == field) {
            return Some(&x.node);
        }
    }
    let mut cur = n;
    for part in field.split('.') {
        cur = match &cur.value {
            Value::Object(m) => &m.iter().rev().find(|x| x.key == part)?.node,
            Value::Array(a) => a.get(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cur)
}

/// Numbers as bytes that sort like the numbers, exact at any size.
fn number_bytes(d: &Decimal, out: &mut Vec<u8>) {
    if d.digits.is_empty() {
        return out.push(1);
    }
    // The value is 0.DIGITS x 10^magnitude.
    let magnitude = d.exp.saturating_add(d.digits.len() as i64) as u64 ^ (1 << 63);
    if d.negative {
        out.push(0);
        out.extend((!magnitude).to_be_bytes());
        out.extend(d.digits.iter().map(|b| !b));
        out.push(0xFF);
    } else {
        out.push(2);
        out.extend(magnitude.to_be_bytes());
        out.extend(&d.digits);
    }
}

fn number_text(d: &Decimal) -> String {
    let digits = std::str::from_utf8(&d.digits).unwrap_or("");
    let point = d.exp.saturating_add(digits.len() as i64); // digits before the point
    let body = if digits.is_empty() {
        "0".to_string()
    } else if d.exp >= 0 && point <= 40 {
        format!("{}{}", digits, "0".repeat(d.exp as usize))
    } else if d.exp < 0 && point > 0 {
        format!(
            "{}.{}",
            &digits[..point as usize],
            &digits[point as usize..]
        )
    } else if d.exp < 0 && point > -20 {
        format!("0.{}{}", "0".repeat(-point as usize), digits)
    } else {
        format!("{}e{}", digits, d.exp)
    };
    format!("{}{}", if d.negative { "-" } else { "" }, body)
}

/// The key in a form where equal keys (under the options) have equal bytes.
pub(super) fn key_bytes(n: &Node, cmp: &Cmp, out: &mut Vec<u8>) {
    if let Some(d) = &n.decoded {
        out.push(b's');
        out.extend_from_slice(cmp.norm(&d.original).as_bytes());
        return;
    }
    match &n.value {
        Value::String(s) => {
            out.push(b's');
            out.extend_from_slice(cmp.norm(s).as_bytes());
        }
        Value::Number(x) => {
            out.push(b'n');
            number_bytes(&x.decimal(), out);
        }
        Value::Null => out.push(b'0'),
        Value::Bool(b) => out.push(if *b { b'2' } else { b'1' }),
        // Length prefixes keep nested keys unambiguous.
        Value::Array(items) => {
            out.push(b'a');
            for it in items {
                nested_key(it, cmp, out);
            }
        }
        Value::Object(members) => {
            out.push(b'o');
            let mut sorted: Vec<_> = members.iter().collect();
            sorted.sort_by(|a, b| a.key.cmp(&b.key));
            for m in sorted {
                out.extend((m.key.len() as u32).to_be_bytes());
                out.extend_from_slice(m.key.as_bytes());
                nested_key(&m.node, cmp, out);
            }
        }
    }
}

fn nested_key(n: &Node, cmp: &Cmp, out: &mut Vec<u8>) {
    let mut b = Vec::new();
    key_bytes(n, cmp, &mut b);
    out.extend((b.len() as u32).to_be_bytes());
    out.extend(b);
}

/// The key as shown: taken from the record itself.
pub(super) fn key_label(n: &Node, field: &str, ordinal: u64) -> String {
    if field.is_empty() {
        return format!("#{}", ordinal);
    }
    match lookup(n, field) {
        None => format!("(no key) #{}", ordinal),
        Some(k) => match (&k.decoded, &k.value) {
            (Some(d), _) => d.original.clone(),
            (None, Value::String(s)) => s.clone(),
            (None, Value::Number(x)) => number_text(&x.decimal()),
            _ => raw_json(k),
        },
    }
}
