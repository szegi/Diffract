//! Equality under the options.

use std::collections::HashMap;

use super::members::Members;
use super::Options;
use crate::json::{compact, Node, Number, Value};
use crate::path::{IgnoreSet, Seg};

/// Preview length for values shown in the change list.
const PREVIEW: usize = 300;

pub struct Cmp<'o> {
    pub o: &'o Options,
    pub ign: IgnoreSet,
    /// Longest value kept in a [`Change`].
    pub preview: usize,
}

impl<'o> Cmp<'o> {
    pub fn new(o: &'o Options) -> (Cmp<'o>, Vec<String>) {
        let (ign, errors) = IgnoreSet::compile(&o.ignore_paths);
        (
            Cmp {
                o,
                ign,
                preview: PREVIEW,
            },
            errors,
        )
    }

    #[inline]
    pub fn ignored(&self, segs: &[Seg]) -> bool {
        self.ign.matches(segs)
    }

    pub(crate) fn norm<'s>(&self, s: &'s str) -> std::borrow::Cow<'s, str> {
        use std::borrow::Cow;
        let mut t: Cow<'s, str> = Cow::Borrowed(if self.o.trim_strings { s.trim() } else { s });
        if self.o.ignore_invisible && crate::text::needs_fold(&t) {
            let f = crate::text::fold(&t);
            t = Cow::Owned(if self.o.trim_strings {
                f.trim().to_string()
            } else {
                f
            });
        }
        if self.o.ignore_case {
            t = Cow::Owned(t.to_lowercase());
        }
        t
    }

    pub fn match_key(&self) -> Option<&str> {
        self.o.array_match_key.as_deref().filter(|k| !k.is_empty())
    }

    /// Does this array pair its items by the match key?
    pub fn is_keyed(&self, items: &[Node]) -> bool {
        match self.match_key() {
            None => false,
            Some(k) => items.iter().any(|n| match &n.value {
                Value::Object(m) => m.iter().any(|x| x.key == k),
                _ => false,
            }),
        }
    }

    pub fn unordered(&self, a: &[Node], b: &[Node]) -> bool {
        self.o.ignore_array_order || self.is_keyed(a) || self.is_keyed(b)
    }

    /// May this array equal one that is compared without its order? The match
    /// key can be in only one of two equal arrays, when it is ignored or null.
    pub(super) fn may_be_unordered(&self, items: &[Node]) -> bool {
        let has_objects = || items.iter().any(|n| matches!(n.value, Value::Object(_)));
        self.o.ignore_array_order
            || self.match_key().is_some() && (!self.ign.is_empty() || has_objects())
    }

    pub fn item_key(&self, n: &Node) -> Option<String> {
        let k = self.match_key()?;
        match &n.value {
            Value::Object(m) => m.iter().rev().find(|x| x.key == k).map(|x| {
                let v = &x.node;
                match &v.value {
                    Value::Number(x) => format!("n:{:?}", x.decimal()),
                    Value::String(s) => format!("s:{}", self.norm(s)),
                    _ => format!("v:{}", compact(v, usize::MAX)),
                }
            }),
            _ => None,
        }
    }

    pub(super) fn has_tolerance(&self) -> bool {
        self.o.number_tolerance > 0.0
    }

    fn num_eq(&self, a: &Number, b: &Number) -> bool {
        if a.same(b) {
            return true;
        }
        if !self.has_tolerance() || !a.value.is_finite() || !b.value.is_finite() {
            return false;
        }
        if let (Some(a), Some(b)) = (a.integer(), b.integer()) {
            return (a - b).unsigned_abs() as f64 <= self.o.number_tolerance;
        }
        // 1.01 - 1.0 is a little more than 0.01 in binary.
        let rounding = f64::EPSILON * a.value.abs().max(b.value.abs());
        (a.value - b.value).abs() <= self.o.number_tolerance + rounding
    }

    pub fn equal<'a, 'b>(
        &self,
        l: &'a Node,
        r: &'b Node,
        ls: &mut Vec<Seg<'a>>,
        rs: &mut Vec<Seg<'b>>,
    ) -> bool {
        // Text that decodes to something is not that something.
        if l.decoded.as_ref().map(|d| d.kind) != r.decoded.as_ref().map(|d| d.kind) {
            return false;
        }
        match (&l.value, &r.value) {
            (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Number(a), Value::Number(b)) => self.num_eq(a, b),
            (Value::String(a), Value::String(b)) => {
                if !self.o.ignore_case && !self.o.trim_strings && !self.o.ignore_invisible {
                    a == b
                } else {
                    self.norm(a) == self.norm(b)
                }
            }
            (Value::Array(a), Value::Array(b)) => {
                if self.unordered(a, b) {
                    self.multiset_equal(a, b, ls, rs)
                } else {
                    if a.len() != b.len() {
                        return false;
                    }
                    for i in 0..a.len() {
                        ls.push(Seg::Index(i));
                        rs.push(Seg::Index(i));
                        let ok = (!self.ign.is_empty() && (self.ignored(ls) || self.ignored(rs)))
                            || self.equal(&a[i], &b[i], ls, rs);
                        ls.pop();
                        rs.pop();
                        if !ok {
                            return false;
                        }
                    }
                    true
                }
            }
            (Value::Object(a), Value::Object(b)) => {
                let (ai, bi) = (Members::new(a), Members::new(b));
                let mut before = None;
                for (i, m) in a.iter().enumerate() {
                    if !ai.is_last(i) {
                        continue;
                    }
                    ls.push(Seg::Key(&m.key));
                    let ok = if !self.ign.is_empty() && self.ignored(ls) {
                        true
                    } else {
                        match bi.find(&m.key) {
                            Some(j) => {
                                rs.push(Seg::Key(&b[j].key));
                                let ign = !self.ign.is_empty() && self.ignored(rs);
                                let mut ok = ign || self.equal(&m.node, &b[j].node, ls, rs);
                                rs.pop();
                                if !self.o.ignore_key_order && !ign {
                                    ok &= before.is_none_or(|p| p < j);
                                    before = Some(j);
                                }
                                ok
                            }
                            None => {
                                self.o.null_equals_missing && matches!(m.node.value, Value::Null)
                            }
                        }
                    };
                    ls.pop();
                    if !ok {
                        return false;
                    }
                }
                for (j, m) in b.iter().enumerate() {
                    if !bi.is_last(j) || ai.find(&m.key).is_some() {
                        continue;
                    }
                    if self.o.null_equals_missing && matches!(m.node.value, Value::Null) {
                        continue;
                    }
                    rs.push(Seg::Key(&m.key));
                    let ign = !self.ign.is_empty() && self.ignored(rs);
                    rs.pop();
                    if !ign {
                        return false;
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn multiset_equal<'a, 'b>(
        &self,
        a: &'a [Node],
        b: &'b [Node],
        ls: &mut Vec<Seg<'a>>,
        rs: &mut Vec<Seg<'b>>,
    ) -> bool {
        let mut bucket: HashMap<u64, Vec<usize>> = HashMap::new();
        let mut rcount = 0;
        for (j, it) in b.iter().enumerate() {
            rs.push(Seg::Index(j));
            if self.ign.is_empty() || !self.ignored(rs) {
                // Hashing borrows `rs` with lifetime 'b; it only pushes/pops.
                let h = self.hash(it, rs);
                bucket.entry(h).or_default().push(j);
                rcount += 1;
            }
            rs.pop();
        }
        let mut lcount = 0;
        let mut used = vec![false; b.len()];
        for (i, it) in a.iter().enumerate() {
            ls.push(Seg::Index(i));
            if !self.ign.is_empty() && self.ignored(ls) {
                ls.pop();
                continue;
            }
            lcount += 1;
            let h = self.hash(it, ls);
            let mut found = false;
            if let Some(cands) = bucket.get(&h) {
                for &j in cands {
                    if used[j] {
                        continue;
                    }
                    rs.push(Seg::Index(j));
                    let eq = self.equal(it, &b[j], ls, rs);
                    rs.pop();
                    if eq {
                        used[j] = true;
                        found = true;
                        break;
                    }
                }
            }
            ls.pop();
            if !found {
                return false;
            }
        }
        lcount == rcount
    }
}
