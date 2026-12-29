//! Text compared the way people order it.

use std::cmp::Ordering;

pub fn parse_number(s: &str) -> Option<f64> {
    let t = s.trim().replace(['_', ' '], "");
    // Words such as "nan" and "infinity" are text, not numbers.
    if !t.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse::<f64>()
        .ok()
        .or_else(|| t.replace(',', ".").parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

/// Case-insensitive comparison that orders digit runs by value
/// ("item 2" before "item 10"); ties fall back to the exact text.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let lower = |s: &str| -> Vec<char> { s.chars().flat_map(char::to_lowercase).collect() };
    let (x, y) = (lower(a), lower(b));
    let (mut x, mut y) = (x.as_slice(), y.as_slice());
    while let (Some(p), Some(q)) = (x.first(), y.first()) {
        let order = if p.is_ascii_digit() && q.is_ascii_digit() {
            let (m, n) = (take_number(&mut x), take_number(&mut y));
            m.len().cmp(&n.len()).then_with(|| m.cmp(n))
        } else {
            (x, y) = (&x[1..], &y[1..]);
            p.cmp(q)
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    x.len().cmp(&y.len()).then_with(|| a.cmp(b))
}

/// Take the digits `text` starts with, without leading zeros.
fn take_number<'t>(text: &mut &'t [char]) -> &'t [char] {
    let end = text.iter().take_while(|c| c.is_ascii_digit()).count();
    let (number, rest) = text.split_at(end);
    *text = rest;
    let zeros = number.iter().take_while(|c| **c == '0').count();
    &number[zeros..]
}
