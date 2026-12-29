//! Hashes that follow the comparison options.

use super::members::Members;
use super::Cmp;
use crate::json::{Node, Value};
use crate::path::Seg;

#[inline]
pub(super) fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn hash_bytes(s: &[u8]) -> u64 {
    // FNV-1a, then mixed.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    mix(h)
}

pub(super) fn hash_str(s: &str) -> u64 {
    hash_bytes(s.as_bytes())
}

/// Stands for an ignored item: it equals anything at the same spot.
pub(super) const IGNORED: u64 = 0xDEAD;

impl<'o> Cmp<'o> {
    /// Nodes that are equal under the options have the same hash. (With a
    /// number tolerance all numbers share one hash.)
    pub fn hash<'a>(&self, n: &'a Node, segs: &mut Vec<Seg<'a>>) -> u64 {
        self.hash_with(n, segs, !self.has_tolerance())
    }

    pub(super) fn hash_with<'a>(&self, n: &'a Node, segs: &mut Vec<Seg<'a>>, exact: bool) -> u64 {
        let h = self.hash_value(n, segs, exact);
        match &n.decoded {
            Some(d) => mix(h ^ d.kind.code() as u64),
            None => h,
        }
    }

    fn hash_value<'a>(&self, n: &'a Node, segs: &mut Vec<Seg<'a>>, exact: bool) -> u64 {
        match &n.value {
            Value::Null => mix(1),
            Value::Bool(b) => mix(2 + *b as u64),
            Value::Number(x) => {
                if !exact {
                    mix(4)
                } else {
                    let d = x.decimal();
                    mix(mix(5) ^ hash_bytes(&d.digits) ^ mix(d.exp as u64) ^ d.negative as u64)
                }
            }
            Value::String(s) => mix(mix(6) ^ hash_str(&self.norm(s))),
            Value::Array(items) => {
                let unordered = self.may_be_unordered(items);
                let mut h: u64 = if unordered { 7 } else { 8 };
                let mut count = 0u64;
                for (i, it) in items.iter().enumerate() {
                    segs.push(Seg::Index(i));
                    if !self.ign.is_empty() && self.ignored(segs) {
                        segs.pop();
                        continue;
                    }
                    let ih = self.hash_with(it, segs, exact);
                    segs.pop();
                    count += 1;
                    if unordered {
                        h = h.wrapping_add(mix(ih));
                    } else {
                        h = mix(h ^ ih);
                    }
                }
                mix(h ^ count.wrapping_mul(0x100_0000_01B3))
            }
            Value::Object(members) => {
                let mut h: u64 = 9;
                let mut order: u64 = 0;
                let idx = Members::new(members);
                for (i, m) in members.iter().enumerate() {
                    if members.len() > 1 && !idx.is_last(i) {
                        continue;
                    }
                    if self.o.null_equals_missing && matches!(m.node.value, Value::Null) {
                        continue;
                    }
                    segs.push(Seg::Key(&m.key));
                    if !self.ign.is_empty() && self.ignored(segs) {
                        segs.pop();
                        continue;
                    }
                    let vh = self.hash_with(&m.node, segs, exact);
                    segs.pop();
                    if !self.o.ignore_key_order {
                        order = mix(order ^ hash_str(&m.key));
                    }
                    h = h.wrapping_add(mix(hash_str(&m.key) ^ vh.rotate_left(17)));
                }
                mix(h ^ order)
            }
        }
    }
}
