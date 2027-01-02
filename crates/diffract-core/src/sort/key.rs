//! What array items are sorted by.

use std::cmp::Ordering;

use super::dates::epoch_number;
use super::{natural_cmp, parse_date, parse_number, SortAs};
use crate::json::{Decimal, Node, Value};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Key {
    Num(Decimal),
    Date(f64),
    Text(String),
    Bool(bool),
    Missing,
}

impl Key {
    fn rank(&self) -> u8 {
        match self {
            Key::Num(_) => 0,
            Key::Date(_) => 1,
            Key::Text(_) => 2,
            Key::Bool(_) => 3,
            Key::Missing => 9,
        }
    }

    pub(super) fn order(&self, other: &Key) -> Ordering {
        match (self, other) {
            (Key::Num(x), Key::Num(y)) => x.cmp(y),
            (Key::Date(x), Key::Date(y)) => x.total_cmp(y),
            (Key::Text(x), Key::Text(y)) => natural_cmp(x, y),
            (Key::Bool(x), Key::Bool(y)) => x.cmp(y),
            _ => self.rank().cmp(&other.rank()),
        }
    }
}

/// A field of an item, or something deeper in it.
pub(crate) fn lookup<'n>(node: &'n Node, field: &str) -> Option<&'n Node> {
    // A field with a literal dot wins over a dotted path.
    if let Value::Object(m) = &node.value {
        if let Some(x) = m.iter().rev().find(|x| x.key == field) {
            return Some(&x.node);
        }
    }
    let mut cur = node;
    for part in field.split('.') {
        cur = match &cur.value {
            Value::Object(m) => &m.iter().rev().find(|x| x.key == part)?.node,
            Value::Array(a) => a.get(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cur)
}

pub(super) fn key_for(node: Option<&Node>, as_: SortAs) -> Key {
    let Some(n) = node else { return Key::Missing };
    match (&n.value, as_) {
        (Value::Null, _) => Key::Missing,
        (Value::Number(x), SortAs::Date) => Key::Date(epoch_number(x.value)),
        (Value::Number(x), SortAs::Text) => Key::Text(x.raw.clone()),
        (Value::Number(x), _) => Key::Num(x.decimal()),
        (Value::String(s), SortAs::Number) => parse_number(s).map_or(Key::Missing, Key::Num),
        (Value::String(s), SortAs::Date) => {
            let timestamp = || s.trim().parse().ok().filter(|t: &f64| t.is_finite());
            let date = parse_date(s).or_else(|| timestamp().map(epoch_number));
            date.map_or(Key::Missing, Key::Date)
        }
        (Value::String(s), SortAs::Text) => Key::Text(s.clone()),
        (Value::String(s), SortAs::Auto) => {
            parse_date(s).map_or_else(|| Key::Text(s.clone()), Key::Date)
        }
        (Value::Bool(b), SortAs::Text) => Key::Text(b.to_string()),
        (Value::Bool(b), _) => Key::Bool(*b),
        (Value::Array(_) | Value::Object(_), SortAs::Text | SortAs::Auto) => {
            Key::Text(crate::json::compact(n, 200))
        }
        _ => Key::Missing,
    }
}
