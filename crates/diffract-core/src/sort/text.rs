//! Text compared the way people order it.

use std::cmp::Ordering;
use std::iter::Peekable;

use crate::json::{Decimal, Number};

/// The exact value of a number written as in JSON. Words such as "nan" and
/// "infinity" are text.
pub fn exact_number(s: &str) -> Option<Decimal> {
    let raw = s.trim();
    if !raw.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = Number {
        value: raw.parse().ok()?,
        raw: raw.strip_prefix('+').unwrap_or(raw).to_string(),
    };
    Some(number.decimal())
}

/// A number as people write it: also with a decimal comma, and with spaces,
/// commas or dots between thousands. A single comma is a decimal one.
pub fn parse_number(s: &str) -> Option<Decimal> {
    let text = s.trim().replace(['_', ' ', '\u{A0}', '\u{202F}'], "");
    let plain = match (text.rfind(','), text.rfind('.')) {
        (None, _) => return exact_number(&text).or_else(|| exact_number(&ungroup(&text, '.')?)),
        (Some(comma), Some(point)) if comma < point => ungroup(&text, ',')?,
        (Some(comma), Some(_)) => {
            let (whole, fraction) = text.split_at(comma);
            format!("{}.{}", ungroup(whole, '.')?, &fraction[1..])
        }
        (Some(_), None) if text.matches(',').count() > 1 => ungroup(&text, ',')?,
        (Some(_), None) => text.replace(',', "."),
    };
    exact_number(&plain)
}

/// The text without the separators between its thousands, when they are where
/// they belong.
fn ungroup(text: &str, separator: char) -> Option<String> {
    let whole = match separator {
        '.' => text,
        _ => text.split('.').next()?,
    };
    let mut groups = whole.trim_start_matches(['-', '+']).split(separator);
    let first = groups.next()?;
    let are_digits = |group: &str| group.bytes().all(|b| b.is_ascii_digit());
    let fits = (1..=3).contains(&first.len()) && are_digits(first);
    let all_fit = fits && groups.all(|group| group.len() == 3 && are_digits(group));
    all_fit.then(|| text.replace(separator, ""))
}

/// Case-insensitive comparison that orders digit runs by value
/// ("item 2" before "item 10"); ties fall back to the exact text.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let lower = |s| str::chars(s).flat_map(char::to_lowercase).peekable();
    let (mut x, mut y) = (lower(a), lower(b));
    while let (Some(&p), Some(&q)) = (x.peek(), y.peek()) {
        let order = if p.is_ascii_digit() && q.is_ascii_digit() {
            number_cmp(&mut x, &mut y)
        } else {
            x.next();
            y.next();
            p.cmp(&q)
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    let rest = x.peek().is_some().cmp(&y.peek().is_some());
    rest.then_with(|| a.cmp(b))
}

/// Compare the whole numbers that both texts start with, and go past them.
fn number_cmp(
    x: &mut Peekable<impl Iterator<Item = char>>,
    y: &mut Peekable<impl Iterator<Item = char>>,
) -> Ordering {
    while x.next_if_eq(&'0').is_some() {}
    while y.next_if_eq(&'0').is_some() {}
    let mut order = Ordering::Equal;
    loop {
        let (p, q) = (
            x.next_if(char::is_ascii_digit),
            y.next_if(char::is_ascii_digit),
        );
        match (p, q) {
            (None, None) => return order,
            // The longer one is larger.
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(p), Some(q)) => order = order.then(p.cmp(&q)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_people_write_them() {
        let is = |text: &str, value: &str| {
            assert_eq!(parse_number(text), exact_number(value), "{text}");
            assert!(parse_number(text).is_some(), "{text}");
        };
        is("1 000", "1000");
        is("4,5", "4.5");
        is("1,000,000", "1000000");
        is("1,000.5", "1000.5");
        is("-1.000,5", "-1000.5");
        is("1.000.000", "1000000");
        is("+7", "7");
        for text in ["1.2.3", "1,2,3", "nan", "1,00.5", "a1", ""] {
            assert_eq!(parse_number(text), None, "{text}");
        }
    }

    #[test]
    fn text_is_ordered_naturally() {
        let sorted = ["", "a", "A2b", "a02c", "a10", "a10b", "b"];
        for (i, a) in sorted.iter().enumerate() {
            for (j, b) in sorted.iter().enumerate() {
                assert_eq!(natural_cmp(a, b), i.cmp(&j), "{a} {b}");
            }
        }
    }
}
