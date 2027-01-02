//! Equality under the options.

use std::sync::atomic::{AtomicBool, Ordering};

use super::matching::Matcher;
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
    /// Set when nobody waits for the result any more. What is found from then
    /// on is wrong.
    pub stop: Option<&'o AtomicBool>,
}

impl<'o> Cmp<'o> {
    pub fn new(o: &'o Options) -> (Cmp<'o>, Vec<String>) {
        let (ign, errors) = IgnoreSet::compile(&o.ignore_paths);
        (
            Cmp {
                o,
                ign,
                preview: PREVIEW,
                stop: None,
            },
            errors,
        )
    }

    #[inline]
    pub(crate) fn is_stopped(&self) -> bool {
        self.stop.is_some_and(|stop| stop.load(Ordering::Relaxed))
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
            || match self.match_key() {
                None => false,
                Some(_) if self.is_key_sure() => self.is_keyed(items),
                Some(_) => !self.ign.is_empty() || has_objects(),
            }
    }

    /// Of two equal arrays, both have items with the match key or neither.
    fn is_key_sure(&self) -> bool {
        self.ign.is_empty() && !self.o.null_equals_missing
    }

    /// Not only do equal values have the same hash, but the same hash also
    /// means that they are equal.
    pub fn hash_is_enough(&self) -> bool {
        !self.has_tolerance() && (self.match_key().is_none() || self.is_key_sure())
    }

    /// The options treat the property as one that is not there.
    pub(super) fn is_missing(&self, node: &Node) -> bool {
        self.o.null_equals_missing && matches!(node.value, Value::Null)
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

    pub(super) fn num_eq(&self, a: &Number, b: &Number) -> bool {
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
                                let counts =
                                    !self.is_missing(&m.node) && !self.is_missing(&b[j].node);
                                if !self.o.ignore_key_order && !ign && counts {
                                    ok &= before.is_none_or(|p| p < j);
                                    before = Some(j);
                                }
                                ok
                            }
                            None => self.is_missing(&m.node),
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
                    if self.is_missing(&m.node) {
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
        ls: &[Seg<'a>],
        rs: &[Seg<'b>],
    ) -> bool {
        let mut matcher = Matcher {
            cmp: self,
            left: a,
            right: b,
            left_path: ls.to_vec(),
            right_path: rs.to_vec(),
        };
        let (left, right) = (self.counted_items(a, ls), self.counted_items(b, rs));
        matcher.all_pair(&left, &right)
    }

    /// The items of an array that are not ignored.
    pub(super) fn counted_items(&self, items: &[Node], path: &[Seg]) -> Vec<usize> {
        if self.ign.is_empty() {
            return (0..items.len()).collect();
        }
        let mut path = path.to_vec();
        let mut is_counted = |i: &usize| {
            path.push(Seg::Index(*i));
            let ignored = self.ignored(&path);
            path.pop();
            !ignored
        };
        (0..items.len()).filter(|i| is_counted(i)).collect()
    }
}
