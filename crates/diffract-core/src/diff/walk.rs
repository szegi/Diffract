//! The walk through both documents that records changes.

use std::collections::HashMap;

use super::describe::{clip, describe_change, previews, real_type};
use super::{Change, ChangeKind, Cmp, Hints, PatchOp, Recorded};
use crate::json::{compact, raw_json, Member, Node, Span, Value};
use crate::path::{pointer_token, push_display, Seg};

pub(super) struct Walk<'a, 'o> {
    pub(super) cmp: &'o Cmp<'o>,
    pub(super) ls: Vec<Seg<'a>>,
    pub(super) rs: Vec<Seg<'a>>,
    pub(super) lpath: String,
    pub(super) rpath: String,
    pub(super) ptr: String,
    pub(super) changes: Vec<Change>,
    pub(super) patch: Vec<PatchOp>,
    pub(super) hints: Hints,
    pub(super) array_paths: HashMap<String, String>,
    /// When set, item pairs of the array at this left path are recorded.
    pub(super) record: Option<Recorded>,
}

pub(super) fn member_span(m: &Member) -> Span {
    Span {
        start: m.key_span.start,
        end: m.node.span.end,
        line: m.key_span.line,
    }
}

impl<'a, 'o> Walk<'a, 'o> {
    pub(super) fn push_l(&mut self, seg: Seg<'a>) -> usize {
        let n = self.lpath.len();
        push_display(&mut self.lpath, seg);
        self.ls.push(seg);
        n
    }

    pub(super) fn pop_l(&mut self, n: usize) {
        self.lpath.truncate(n);
        self.ls.pop();
    }

    pub(super) fn push_r(&mut self, seg: Seg<'a>) -> usize {
        let n = self.rpath.len();
        push_display(&mut self.rpath, seg);
        self.rs.push(seg);
        n
    }

    pub(super) fn pop_r(&mut self, n: usize) {
        self.rpath.truncate(n);
        self.rs.pop();
    }

    pub(super) fn push_ptr(&mut self, tok: &str) -> usize {
        let n = self.ptr.len();
        self.ptr.push('/');
        self.ptr.push_str(&pointer_token(tok));
        n
    }

    pub(super) fn ignored_l(&self) -> bool {
        !self.cmp.ign.is_empty() && self.cmp.ignored(&self.ls)
    }

    pub(super) fn ignored_r(&self) -> bool {
        !self.cmp.ign.is_empty() && self.cmp.ignored(&self.rs)
    }

    pub(super) fn node(&mut self, l: &'a Node, r: &'a Node, lspan: Span, rspan: Span) {
        if self.cmp.is_stopped() || self.ignored_l() || self.ignored_r() {
            return;
        }
        if l.decoded.as_ref().map(|d| d.kind) != r.decoded.as_ref().map(|d| d.kind) {
            // Only one side is a string holding this kind of content.
            self.modified(l, r, lspan, rspan);
            return;
        }
        if l.decoded.is_some() {
            // Content decoded from a string is compared field by field, but
            // in the real document it is still a string: patch it as one.
            let (pl, cl) = (self.patch.len(), self.changes.len());
            self.node_inner(l, r, lspan, rspan);
            self.patch.truncate(pl);
            if self.changes.len() > cl {
                self.patch.push(PatchOp::replace(&self.ptr, raw_json(r)));
            }
            return;
        }
        self.node_inner(l, r, lspan, rspan);
    }

    fn node_inner(&mut self, l: &'a Node, r: &'a Node, lspan: Span, rspan: Span) {
        match (&l.value, &r.value) {
            (Value::Object(lm), Value::Object(rm)) => self.object(l, r, lm, rm),
            (Value::Array(la), Value::Array(ra)) => self.array(la, ra),
            _ => {
                // Scalars and mismatched types never look at the path.
                if !self.cmp.equal(l, r, &mut Vec::new(), &mut Vec::new()) {
                    self.modified(l, r, lspan, rspan);
                }
            }
        }
    }

    pub(super) fn modified(&mut self, l: &Node, r: &Node, lspan: Span, rspan: Span) {
        let (lt, rt) = (real_type(l), real_type(r));
        let mismatch = l.decoded.as_ref().map(|d| d.kind) != r.decoded.as_ref().map(|d| d.kind);
        let (delta, invisible) = if mismatch {
            (None, None)
        } else {
            describe_change(l, r)
        };
        let (left_value, right_value) = if mismatch {
            (
                clip(raw_json(l), self.cmp.preview),
                clip(raw_json(r), self.cmp.preview),
            )
        } else {
            previews(l, r, self.cmp.preview)
        };
        self.changes.push(Change {
            delta,
            invisible,
            kind: ChangeKind::Modified,
            type_changed: lt != rt,
            left_path: Some(self.lpath.clone()),
            right_path: Some(self.rpath.clone()),
            left_value: Some(left_value),
            right_value: Some(right_value),
            left_span: Some(lspan),
            right_span: Some(rspan),
            left_type: Some(lt),
            right_type: Some(rt),
            ..Default::default()
        });
        self.patch.push(PatchOp::replace(&self.ptr, raw_json(r)));
    }

    pub(super) fn removed(&mut self, l: &Node, span: Span) {
        self.changes.push(Change {
            kind: ChangeKind::Removed,
            type_changed: false,
            left_path: Some(self.lpath.clone()),
            right_path: None,
            left_value: Some(compact(l, self.cmp.preview)),
            right_value: None,
            left_span: Some(span),
            right_span: None,
            left_type: Some(real_type(l)),
            right_type: None,
            ..Default::default()
        });
    }

    pub(super) fn added(&mut self, r: &Node, span: Span) {
        self.changes.push(Change {
            kind: ChangeKind::Added,
            type_changed: false,
            left_path: None,
            right_path: Some(self.rpath.clone()),
            left_value: None,
            right_value: Some(compact(r, self.cmp.preview)),
            left_span: None,
            right_span: Some(span),
            left_type: None,
            right_type: Some(real_type(r)),
            ..Default::default()
        });
    }
}
