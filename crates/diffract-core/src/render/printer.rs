use std::collections::HashMap;

use super::printed::Aligning;
use super::{Layout, Marks, Owner, Printed};
use crate::diff::ChangeKind;
use crate::json::{quote, write_string, Node, Value};
use crate::path::{push_display, Seg};
use crate::side::Side;

/// Print a document, marking the lines of every difference.
pub(crate) fn print(root: &Node, layout: &Layout, marks: Option<&Marks>) -> Printed {
    let mut printer = Printer {
        layout,
        marks,
        indent: match layout.indent {
            0 => "\t".to_string(),
            n => " ".repeat(n),
        },
        segs: Vec::new(),
        path: String::new(),
        renamed_parent: Owner::Nobody,
        in_moved: false,
        out: Printed::new(marks.map_or(0, |m| m.changes.len())),
    };
    if layout.filter.is_none_or(|f| f.keeps(root)) {
        let place = Place {
            key: None,
            comma: false,
            depth: 0,
        };
        let whole = layout.filter.is_none_or(|f| f.whole(root));
        printer.node(root, place, Owner::Nobody, whole);
    }
    printer.out
}

struct Printer<'a, 'l> {
    layout: &'l Layout<'l>,
    marks: Option<&'l Marks<'l>>,
    /// Text of one indentation level.
    indent: String,
    /// Where the printer is, as segments and as display text.
    segs: Vec<Seg<'a>>,
    path: String,
    /// The rename that owns the object or array around the current line.
    renamed_parent: Owner,
    in_moved: bool,
    out: Printed,
}

/// Where a node is written.
#[derive(Clone, Copy)]
struct Place<'a> {
    key: Option<&'a str>,
    comma: bool,
    depth: usize,
}

struct Owners {
    /// Owner of the node's own lines.
    own: Owner,
    /// Owner passed on to what is inside it.
    inner: Owner,
}

/// The last one of each name among the properties of an object, when a name
/// is repeated.
fn last_of_repeated<'a>(children: &[(Seg<'a>, &'a Node)]) -> HashMap<&'a str, &'a Node> {
    let key = |(seg, _): &(Seg<'a>, &'a Node)| match *seg {
        Seg::Key(key) => Some(key),
        Seg::Index(_) => None,
    };
    let is_known = |at: usize| {
        let name = key(&children[at]);
        children[..at].iter().any(|child| key(child) == name)
    };
    const FEW: usize = 16;
    if children.len() <= FEW && !(0..children.len()).any(is_known) {
        return HashMap::new();
    }
    let named = children
        .iter()
        .filter_map(|child| Some((key(child)?, child.1)));
    let last: HashMap<_, _> = named.collect();
    if last.len() == children.len() {
        return HashMap::new();
    }
    last
}

/// Aligns every line that holds a scalar, whatever its value.
const SCALAR: &str = "v";

impl<'a> Printer<'a, '_> {
    fn node(&mut self, n: &'a Node, place: Place<'a>, outer: Owner, whole: bool) {
        let first_line = self.out.line_count();
        let own = self.owner_here(outer);
        let (was_in_moved, was_renamed) = (self.in_moved, self.renamed_parent);
        self.in_moved |= self.is(own, ChangeKind::Moved);
        // A rename owns only the first and last line of an object or array;
        // what is inside has its own changes.
        let mut owners = Owners { own, inner: own };
        if own != outer && self.is(own, ChangeKind::Renamed) {
            owners.inner = outer;
            self.renamed_parent = own;
        }
        self.value(n, place, owners, whole);
        (self.in_moved, self.renamed_parent) = (was_in_moved, was_renamed);
        let decoded = n.decoded.as_ref().map(|d| d.kind);
        self.out.set_decoded(first_line, decoded);
    }

    fn is(&self, owner: Owner, kind: ChangeKind) -> bool {
        self.marks.is_some_and(|m| m.is(owner, kind))
    }

    /// The change at the current path, or whatever owns the parent.
    fn owner_here(&mut self, outer: Owner) -> Owner {
        let Some(marks) = self.marks else {
            return outer;
        };
        if let Some(&change) = marks.at.get(self.path.as_str()) {
            let line = self.out.line_count();
            self.out.change_line[change].get_or_insert(line);
            return Owner::of_change(change);
        }
        if outer == Owner::Nobody && marks.ignored.matches(&self.segs) {
            return Owner::Ignored;
        }
        outer
    }

    fn value(&mut self, n: &'a Node, place: Place<'a>, owners: Owners, whole: bool) {
        if let (true, Some(d)) = (self.layout.raw, &n.decoded) {
            return self.line(place, &quote(&d.original), owners.own, SCALAR);
        }
        match &n.value {
            Value::Null => self.line(place, "null", owners.own, SCALAR),
            Value::Bool(true) => self.line(place, "true", owners.own, SCALAR),
            Value::Bool(false) => self.line(place, "false", owners.own, SCALAR),
            Value::Number(x) => self.line(place, &x.raw, owners.own, SCALAR),
            Value::String(s) => self.line(place, &quote(s), owners.own, SCALAR),
            Value::Array(items) => {
                let children = (0..items.len()).map(|i| (Seg::Index(i), &items[i]));
                self.container(children.collect(), ["[", "]"], place, owners, whole);
            }
            Value::Object(members) => {
                let children = members.iter().map(|m| (Seg::Key(&m.key), &m.node));
                self.container(children.collect(), ["{", "}"], place, owners, whole);
            }
        }
    }

    fn container(
        &mut self,
        children: Vec<(Seg<'a>, &'a Node)>,
        [open, close]: [&str; 2],
        place: Place<'a>,
        owners: Owners,
        whole: bool,
    ) {
        if children.is_empty() {
            let both = format!("{open}{close}");
            return self.line(place, &both, owners.own, &both);
        }
        let first = Place {
            comma: false,
            ..place
        };
        self.line(first, open, owners.own, open);
        let mut children = self.in_display_order(children);
        if let (Some(filter), false) = (self.layout.filter, whole) {
            children.retain(|(_, n)| filter.keeps(n));
        }
        // Of a repeated name only the last one is compared, so no difference
        // is in the others.
        let names = match (self.marks, children.first()) {
            (Some(_), Some((Seg::Key(_), _))) => last_of_repeated(&children),
            _ => HashMap::new(),
        };
        let count = children.len();
        for (i, (seg, node)) in children.into_iter().enumerate() {
            let child = Place {
                key: match seg {
                    Seg::Key(k) => Some(k),
                    Seg::Index(_) => None,
                },
                comma: i + 1 < count,
                depth: place.depth + 1,
            };
            let is_hidden = child.key.and_then(|key| names.get(key));
            let is_hidden = is_hidden.is_some_and(|last| !std::ptr::eq(*last, node));
            let marks = self.marks;
            if is_hidden {
                self.marks = None;
            }
            let whole = whole || self.layout.filter.is_none_or(|f| f.whole(node));
            let parent = self.path.len();
            push_display(&mut self.path, seg);
            self.segs.push(seg);
            self.node(node, child, owners.inner, whole);
            self.marks = marks;
            self.segs.pop();
            self.path.truncate(parent);
        }
        self.line(Place { key: None, ..place }, close, owners.own, close);
    }

    fn in_display_order(&self, mut children: Vec<(Seg<'a>, &'a Node)>) -> Vec<(Seg<'a>, &'a Node)> {
        let is_object = matches!(children[0].0, Seg::Key(_));
        if is_object && self.layout.sort_keys {
            children.sort_by_key(|(seg, _)| match *seg {
                Seg::Key(k) => k,
                Seg::Index(_) => "",
            });
            return children;
        }
        let order = self.layout.hints.and_then(|h| {
            let orders = if is_object { &h.objects } else { &h.arrays };
            orders.get(&self.path)
        });
        match order {
            Some(order) if order.len() == children.len() => {
                order.iter().map(|&i| children[i]).collect()
            }
            _ => children,
        }
    }

    /// `structure` says what kind of line this is: lines no change touches
    /// align on that alone, so values that are equal under the options (case,
    /// tolerance, ...) still line up.
    fn line(&mut self, place: Place, body: &str, owner: Owner, structure: &str) {
        let text = self.out.text_mut();
        for _ in 0..place.depth {
            text.push_str(&self.indent);
        }
        if let Some(key) = place.key {
            write_string(text, key);
            text.push_str(": ");
        }
        text.push_str(body);
        if place.comma {
            text.push(',');
        }
        let moved = self.in_moved || self.is(owner, ChangeKind::Moved);
        let mut key = AlignKey::new(place);
        match owner {
            Owner::Change(index) => key.changed_line(index, body, self.only_side(moved)),
            Owner::Nobody | Owner::Ignored => key.unchanged_line(structure),
        }
        let aligning = Aligning {
            key: key.0,
            renamed_parent: self.renamed_parent,
            is_moved: moved,
        };
        self.out.end_line(owner, aligning);
    }

    /// The document a moved item's line belongs to: its two copies never
    /// align with each other.
    fn only_side(&self, moved: bool) -> Option<Side> {
        self.marks.filter(|_| moved).map(|m| m.side)
    }
}

/// FNV-1a over everything that has to agree for two lines to share a row.
struct AlignKey(u64);

impl AlignKey {
    fn new(place: Place) -> AlignKey {
        let mut key = AlignKey(0xcbf2_9ce4_8422_2325);
        key.add(&(place.depth as u64).to_le_bytes());
        if let Some(k) = place.key {
            key.add(b"k");
            key.add(k.as_bytes());
        }
        key
    }

    fn unchanged_line(&mut self, structure: &str) {
        self.add(b"\x01");
        self.add(structure.as_bytes());
    }

    /// Lines of different changes never align with each other.
    fn changed_line(&mut self, change: u32, body: &str, only_side: Option<Side>) {
        self.add(&u64::from(change).to_le_bytes());
        match only_side {
            None => {}
            Some(Side::Left) => self.add(b"L"),
            Some(Side::Right) => self.add(b"R"),
        }
        self.add(b"\x02");
        self.add(body.as_bytes());
    }

    fn add(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
}
