//! Recognising properties whose name changed.

use std::collections::HashMap;

use super::describe::real_type;
use super::similar::ALIKE;
use super::walk::Walk;
use crate::json::{compact, Member, Node, Value};
use crate::path::Seg;

/// Beyond this many combinations names are not checked for typos.
const MAX_TYPO_PAIRS: usize = 40_000;

/// A property that exists on one side only.
struct Prop<'a> {
    index: usize,
    member: &'a Member,
    /// The name without case and separators.
    name: String,
    hash: u64,
}

/// How strongly two properties look like one that was renamed, weakest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Evidence {
    SameValue,
    Typo,
    SameName,
    SameNameAndValue,
}

fn same_type(l: &Prop, r: &Prop) -> bool {
    real_type(&l.member.node) == real_type(&r.member.node)
}

impl<'a, 'o> Walk<'a, 'o> {
    /// Pair properties that disappeared with ones that appeared: the same name
    /// in another style (`userName` / `user_name`), a one-letter typo with a
    /// matching value (`adress` / `address`), or a value distinctive enough
    /// to recognise under a new name.
    pub(super) fn match_renames(
        &self,
        lm: &'a [Member],
        rm: &'a [Member],
        left_only: &[usize],
        right_only: &[usize],
    ) -> Vec<(usize, usize)> {
        if left_only.is_empty() || right_only.is_empty() {
            return Vec::new();
        }
        let left = self.props(lm, left_only, &self.ls);
        let right = self.props(rm, right_only, &self.rs);
        let mut found = by_name_or_value(&left, &right);
        if left.len() * right.len() <= MAX_TYPO_PAIRS {
            for (p, l) in left.iter().enumerate() {
                for (q, r) in right.iter().enumerate() {
                    if one_typo(&l.name, &r.name) && same_type(l, r) && self.alike(l, r) {
                        found.push((Evidence::Typo, p, q));
                    }
                }
            }
        }
        // Best evidence first; every property is used once.
        found.sort_by(|a, b| b.0.cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        let (mut left_used, mut right_used) = (vec![false; left.len()], vec![false; right.len()]);
        let mut pairs = Vec::new();
        for (_, p, q) in found {
            if !left_used[p] && !right_used[q] {
                left_used[p] = true;
                right_used[q] = true;
                pairs.push((left[p].index, right[q].index));
            }
        }
        pairs
    }

    fn props(&self, members: &'a [Member], which: &[usize], parent: &[Seg<'a>]) -> Vec<Prop<'a>> {
        // Ignored parts of the values do not count, so hash with real paths.
        let mut segs = parent.to_vec();
        which
            .iter()
            .map(|&index| {
                let member = &members[index];
                segs.push(Seg::Key(&member.key));
                let hash = self.cmp.hash_with(&member.node, &mut segs, true);
                segs.pop();
                let name = normalize_key(&member.key);
                Prop {
                    index,
                    member,
                    name,
                    hash,
                }
            })
            .collect()
    }

    /// The same value, or objects with enough in common.
    fn alike(&self, l: &Prop<'a>, r: &Prop<'a>) -> bool {
        if l.hash == r.hash {
            return true;
        }
        let sig = |p: &Prop<'a>, parent: &[Seg<'a>]| {
            let mut segs = parent.to_vec();
            segs.push(Seg::Key(&p.member.key));
            self.cmp.sig(&p.member.node, &mut segs)
        };
        match (sig(l, &self.ls), sig(r, &self.rs)) {
            (Some(x), Some(y)) => x.score(&y) >= ALIKE,
            _ => false,
        }
    }
}

fn by_name_or_value(left: &[Prop], right: &[Prop]) -> Vec<(Evidence, usize, usize)> {
    let mut names: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut values: HashMap<u64, Vec<usize>> = HashMap::new();
    for (q, r) in right.iter().enumerate() {
        names.entry(&r.name).or_default().push(q);
        values.entry(r.hash).or_default().push(q);
    }
    let mut left_count: HashMap<u64, usize> = HashMap::new();
    for l in left {
        *left_count.entry(l.hash).or_insert(0) += 1;
    }
    let mut found = Vec::new();
    for (p, l) in left.iter().enumerate() {
        let same_name = names.get(l.name.as_str()).filter(|_| !l.name.is_empty());
        for &q in same_name.into_iter().flatten() {
            if l.hash == right[q].hash {
                found.push((Evidence::SameNameAndValue, p, q));
            } else if same_type(l, &right[q]) {
                found.push((Evidence::SameName, p, q));
            }
        }
        // By value alone it must be unambiguous.
        if let Some(&[q]) = values.get(&l.hash).map(Vec::as_slice) {
            if left_count[&l.hash] == 1 && distinctive(&l.member.node) {
                found.push((Evidence::SameValue, p, q));
            }
        }
    }
    found
}

fn normalize_key(k: &str) -> String {
    k.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// One letter added, dropped or replaced in a longer name (`adress` /
/// `address`). Differences in digits or in a final letter are deliberate
/// (`line1` / `line2`, `priceA` / `priceB`).
fn one_typo(a: &str, b: &str) -> bool {
    let (x, y): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let digits = |v: &[char]| {
        v.iter()
            .filter(|c| c.is_numeric())
            .copied()
            .collect::<Vec<_>>()
    };
    x.len().min(y.len()) >= 5
        && a != b
        && digits(&x) == digits(&y)
        && !(x.len() == y.len() && x.last() != y.last())
        && edit_distance_at_most_one(&x, &y)
}

fn edit_distance_at_most_one(a: &[char], b: &[char]) -> bool {
    let (a, b) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if b.len() - a.len() > 1 {
        return false;
    }
    let mut i = 0;
    while i < a.len() && a[i] == b[i] {
        i += 1;
    }
    if i >= a.len() {
        return true;
    }
    if a.len() == b.len() {
        a[i + 1..] == b[i + 1..]
    } else {
        a[i..] == b[i + 1..]
    }
}

/// Values specific enough that equality suggests the same property.
fn distinctive(n: &Node) -> bool {
    match &n.value {
        Value::String(s) => s.chars().count() >= 4,
        Value::Number(x) => x.decimal().digits.len() >= 4,
        Value::Array(_) | Value::Object(_) => compact(n, 16).len() >= 8,
        _ => false,
    }
}
