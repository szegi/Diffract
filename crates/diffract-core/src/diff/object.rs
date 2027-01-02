//! Comparing the properties of two objects.

use std::collections::{HashMap, HashSet};

use super::describe::{clip, describe_change, previews, real_type};
use super::members::Members;
use super::walk::{member_span, Walk};
use super::{Change, ChangeKind, PatchOp};
use crate::json::{quote, raw_json, Member, Node, Value};
use crate::path::{pointer_token, Seg};

/// The properties of both versions of an object.
struct Props<'a> {
    left: Members<'a>,
    right: Members<'a>,
    /// Properties on one side only, and not ignored.
    left_only: Vec<usize>,
    right_only: Vec<usize>,
    /// Left index to right index of properties whose name changed.
    renames: HashMap<usize, usize>,
}

impl Props<'_> {
    /// Where property `i` of the left object is in the right one, under the
    /// same or a new name.
    fn counterpart(&self, i: usize, m: &Member) -> Option<usize> {
        let same_name = self.right.find(&m.key);
        same_name.or_else(|| self.renames.get(&i).copied())
    }
}

fn rising(v: &[usize]) -> bool {
    v.windows(2).all(|w| w[0] < w[1])
}

impl<'a, 'o> Walk<'a, 'o> {
    pub(super) fn object(&mut self, l: &'a Node, r: &'a Node, lm: &'a [Member], rm: &'a [Member]) {
        let props = self.pair_props(lm, rm);
        self.left_props(&props);
        self.added_props(&props);

        let o = self.cmp.o;
        if o.ignore_key_order && !o.sort_keys {
            self.lay_out_like_left(&props);
        }
        if !o.ignore_key_order {
            self.compare_key_order(&props, l, r);
        }
    }

    fn pair_props(&mut self, lm: &'a [Member], rm: &'a [Member]) -> Props<'a> {
        let null_is_missing = self.cmp.o.null_equals_missing;
        let missing = |m: &Member| null_is_missing && matches!(m.node.value, Value::Null);
        let (left, right) = (Members::new(lm), Members::new(rm));
        let mut left_only = Vec::new();
        for (i, m) in left.iter() {
            if right.find(&m.key).is_none() && !missing(m) {
                let n = self.push_l(Seg::Key(&m.key));
                if !self.ignored_l() {
                    left_only.push(i);
                }
                self.pop_l(n);
            }
        }
        let mut right_only = Vec::new();
        for (j, m) in right.iter() {
            if left.find(&m.key).is_none() && !missing(m) {
                let n = self.push_r(Seg::Key(&m.key));
                if !self.ignored_r() {
                    right_only.push(j);
                }
                self.pop_r(n);
            }
        }
        let renames = if self.cmp.o.detect_renames {
            let pairs = self.match_renames(lm, rm, &left_only, &right_only);
            pairs.into_iter().collect()
        } else {
            HashMap::new()
        };
        Props {
            left,
            right,
            left_only,
            right_only,
            renames,
        }
    }

    /// Everything the left object has: compared, renamed or removed.
    fn left_props(&mut self, props: &Props<'a>) {
        let removed: HashSet<usize> = props.left_only.iter().copied().collect();
        let rm = props.right.list;
        for (i, m) in props.left.iter() {
            let ln = self.push_l(Seg::Key(&m.key));
            let pn = self.push_ptr(&m.key);
            if !self.ignored_l() {
                if let Some(j) = props.right.find(&m.key) {
                    let rn = self.push_r(Seg::Key(&rm[j].key));
                    self.node(&m.node, &rm[j].node, member_span(m), member_span(&rm[j]));
                    self.pop_r(rn);
                } else if let Some(&j) = props.renames.get(&i) {
                    self.renamed(m, &rm[j], pn);
                } else if removed.contains(&i) {
                    self.removed(&m.node, member_span(m));
                    self.patch.push(PatchOp::remove(&self.ptr));
                }
            }
            self.ptr.truncate(pn);
            self.pop_l(ln);
        }
    }

    fn added_props(&mut self, props: &Props<'a>) {
        let renamed: HashSet<usize> = props.renames.values().copied().collect();
        for &j in props.right_only.iter().filter(|j| !renamed.contains(j)) {
            let m = &props.right.list[j];
            let rn = self.push_r(Seg::Key(&m.key));
            let pn = self.push_ptr(&m.key);
            self.added(&m.node, member_span(m));
            self.patch.push(PatchOp::add(&self.ptr, raw_json(&m.node)));
            self.ptr.truncate(pn);
            self.pop_r(rn);
        }
    }

    /// Print the right object in the left one's property order. Renamed
    /// properties sit where the old name was, and properties found only on
    /// the right stay after their neighbour.
    fn lay_out_like_left(&mut self, props: &Props<'a>) {
        let slots: Vec<usize> = props
            .left
            .iter()
            .filter_map(|(i, m)| props.counterpart(i, m))
            .collect();
        if rising(&slots) {
            return;
        }
        let placed: HashSet<usize> = slots.iter().copied().collect();
        let mut after: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
        let mut anchor = None;
        for j in 0..props.right.list.len() {
            if placed.contains(&j) {
                anchor = Some(j);
            } else {
                after.entry(anchor).or_default().push(j);
            }
        }
        let mut order = after.remove(&None).unwrap_or_default();
        for j in slots {
            order.push(j);
            order.extend(after.remove(&Some(j)).unwrap_or_default());
        }
        self.hints.objects.insert(self.rpath.clone(), order);
    }

    /// Report the shared properties if they are in a different order.
    fn compare_key_order(&mut self, props: &Props<'a>, l: &Node, r: &Node) {
        let rm = props.right.list;
        let mut common = Vec::new();
        for (_, m) in props.left.iter() {
            let Some(j) = props.right.find(&m.key) else {
                continue;
            };
            if self.cmp.is_missing(&m.node) || self.cmp.is_missing(&rm[j].node) {
                continue;
            }
            self.rs.push(Seg::Key(&rm[j].key));
            if !self.ignored_r() {
                common.push(j);
            }
            self.rs.pop();
        }
        if rising(&common) {
            return;
        }
        let names = |order: &[usize]| {
            let quoted: Vec<String> = order.iter().map(|&j| quote(&rm[j].key)).collect();
            Some(clip(quoted.join(", "), self.cmp.preview))
        };
        let left_value = names(&common);
        common.sort_unstable();
        let right_value = names(&common);
        self.changes.push(Change {
            kind: ChangeKind::Reordered,
            left_path: Some(self.lpath.clone()),
            right_path: Some(self.rpath.clone()),
            left_value,
            right_value,
            left_span: Some(l.span),
            right_span: Some(r.span),
            left_type: Some("object"),
            right_type: Some("object"),
            ..Default::default()
        });
    }

    /// `lm` was renamed to `rm`. `self.ptr` points at the old name; `parent`
    /// is the length of the parent object's pointer.
    fn renamed(&mut self, lm: &'a Member, rm: &'a Member, parent: usize) {
        let from = self.ptr.clone();
        let to = format!("{}/{}", &self.ptr[..parent], pointer_token(&rm.key));
        let rn = self.push_r(Seg::Key(&rm.key));
        self.patch.push(PatchOp::rename(from, &to));
        let containers = matches!(
            (&lm.node.value, &rm.node.value),
            (Value::Object(_), Value::Object(_)) | (Value::Array(_), Value::Array(_))
        );
        let equal = self.cmp.equal(
            &lm.node,
            &rm.node,
            &mut self.ls.clone(),
            &mut self.rs.clone(),
        );
        let (delta, invisible) = if containers || equal {
            (None, None)
        } else {
            describe_change(&lm.node, &rm.node)
        };
        let (lt, rt) = (real_type(&lm.node), real_type(&rm.node));
        let (left_value, right_value) = previews(&lm.node, &rm.node, self.cmp.preview);
        self.changes.push(Change {
            kind: ChangeKind::Renamed,
            type_changed: lt != rt,
            left_path: Some(self.lpath.clone()),
            right_path: Some(self.rpath.clone()),
            left_value: Some(left_value),
            right_value: Some(right_value),
            left_span: Some(member_span(lm)),
            right_span: Some(member_span(rm)),
            left_type: Some(lt),
            right_type: Some(rt),
            left_key: Some(lm.key.clone()),
            right_key: Some(rm.key.clone()),
            value_changed: !equal,
            delta,
            invisible,
        });
        // Nested differences are reported under the new name; scalar value
        // changes are part of the rename itself.
        let saved = std::mem::replace(&mut self.ptr, to);
        if containers {
            self.node(&lm.node, &rm.node, member_span(lm), member_span(rm));
        } else if !equal {
            self.patch
                .push(PatchOp::replace(&self.ptr, raw_json(&rm.node)));
        }
        self.ptr = saved;
        self.pop_r(rn);
    }
}
