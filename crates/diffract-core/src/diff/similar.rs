//! Recognising objects that are versions of the same item.

use std::collections::{HashMap, HashSet};

use super::hash::{hash_str, mix};
use super::members::Members;
use super::Cmp;
use crate::json::{Member, Node, Value};
use crate::path::Seg;

/// Properties that usually identify a record.
const ID_KEYS: [&str; 8] = ["id", "_id", "uuid", "guid", "key", "sku", "slug", "code"];

/// What two objects are matched on: a hash per property (name and value).
pub(super) struct Sig {
    pub(super) pairs: Vec<u64>,
    pub(super) id: Option<u64>,
}

impl Sig {
    /// Share of properties in common, 0..=1000; the same identifier counts
    /// as at least half.
    pub(super) fn score(&self, other: &Sig) -> u32 {
        let total = self.pairs.len().max(other.pairs.len());
        if total == 0 {
            return 1000;
        }
        let (mut i, mut j, mut same) = (0, 0, 0usize);
        while i < self.pairs.len() && j < other.pairs.len() {
            match self.pairs[i].cmp(&other.pairs[j]) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    same += 1;
                    i += 1;
                    j += 1;
                }
            }
        }
        let s = (same * 1000 / total) as u32;
        if self.id.is_some() && self.id == other.id {
            500 + s / 2
        } else {
            s
        }
    }
}

/// Objects need this score to count as the same item.
pub(super) const ALIKE: u32 = 500;

/// Up to this many pairs every combination is considered; beyond it only
/// pairs that share something distinctive are.
pub(super) const ALL_PAIRS: usize = 4_000_000;

/// How many items that share a property are considered beyond that.
const NEAR: usize = 64;

pub(super) fn ids<'s>(sigs: impl Iterator<Item = &'s Sig>) -> HashSet<u64> {
    sigs.filter_map(|s| s.id).collect()
}

/// An item whose identifier exists on the other side only ever pairs with
/// that one.
pub(super) fn ids_allow(l: &Sig, r: &Sig, lids: &HashSet<u64>, rids: &HashSet<u64>) -> bool {
    l.id == r.id
        || !(l.id.is_some_and(|i| rids.contains(&i)) || r.id.is_some_and(|i| lids.contains(&i)))
}

/// Best one-to-one pairing of similar objects.
pub(super) fn match_similar(l: &[(usize, Sig)], r: &[(usize, Sig)]) -> Vec<(usize, usize)> {
    if l.is_empty() || r.is_empty() {
        return Vec::new();
    }
    let limit = if l.len() * r.len() <= ALL_PAIRS {
        usize::MAX
    } else {
        NEAR
    };
    let (lids, rids) = (ids(l.iter().map(|x| &x.1)), ids(r.iter().map(|x| &x.1)));
    let mut index: HashMap<u64, Vec<u32>> = HashMap::new();
    for (q, (_, s)) in r.iter().enumerate() {
        for p in &s.pairs {
            index.entry(*p).or_default().push(q as u32);
        }
    }
    let mut scored: Vec<(u32, usize, usize)> = Vec::new();
    let mut cands: Vec<u32> = Vec::new();
    // How many items on the left had a property so far.
    let mut seen: HashMap<u64, usize> = HashMap::new();
    for (p, (_, s)) in l.iter().enumerate() {
        cands.clear();
        for h in &s.pairs {
            let Some(list) = index.get(h) else {
                continue;
            };
            if list.len() <= limit {
                cands.extend_from_slice(list);
                continue;
            }
            // Too many have this property: the ones at about the same place.
            let seen = seen.entry(*h).or_default();
            let from = seen.saturating_sub(NEAR / 2).min(list.len() - NEAR);
            cands.extend_from_slice(&list[from..from + NEAR]);
            *seen += 1;
        }
        cands.sort_unstable();
        cands.dedup();
        for &q in &cands {
            let other = &r[q as usize].1;
            if ids_allow(s, other, &lids, &rids) {
                let score = s.score(other);
                if score >= ALIKE {
                    scored.push((score, p, q as usize));
                }
            }
        }
    }
    scored.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let (mut ul, mut ur) = (vec![false; l.len()], vec![false; r.len()]);
    let mut out = Vec::new();
    for (_, p, q) in scored {
        if !ul[p] && !ur[q] {
            ul[p] = true;
            ur[q] = true;
            out.push((l[p].0, r[q].0));
        }
    }
    out
}

/// Two objects with exactly the same property names.
pub(super) fn same_keys(l: &Node, r: &Node) -> bool {
    match (&l.value, &r.value) {
        (Value::Object(a), Value::Object(b)) => {
            let names = |m: &[Member]| m.iter().map(|x| x.key.clone()).collect::<HashSet<String>>();
            !a.is_empty() && names(a) == names(b)
        }
        _ => false,
    }
}

impl<'o> Cmp<'o> {
    /// Matching signature of an object; `segs` is its path.
    pub(super) fn sig<'a>(&self, n: &'a Node, segs: &mut Vec<Seg<'a>>) -> Option<Sig> {
        let Value::Object(m) = &n.value else {
            return None;
        };
        let idx = Members::new(m);
        let mut pairs = Vec::with_capacity(m.len());
        let mut id: Option<(usize, u64)> = None;
        for (i, x) in m.iter().enumerate() {
            if !idx.is_last(i)
                || (self.o.null_equals_missing && matches!(x.node.value, Value::Null))
            {
                continue;
            }
            segs.push(Seg::Key(&x.key));
            if self.ign.is_empty() || !self.ignored(segs) {
                let p = mix(hash_str(&x.key) ^ self.hash_with(&x.node, segs, true).rotate_left(17));
                pairs.push(p);
                if matches!(x.node.value, Value::String(_) | Value::Number(_)) {
                    if let Some(rank) = ID_KEYS.iter().position(|k| *k == x.key) {
                        if id.is_none_or(|(r, _)| rank < r) {
                            id = Some((rank, p));
                        }
                    }
                }
            }
            segs.pop();
        }
        pairs.sort_unstable();
        Some(Sig {
            pairs,
            id: id.map(|x| x.1),
        })
    }
}
