//! Where the listed changes land in one array: which items pair up, which
//! were added, removed or moved, and which cells changed.

use std::collections::HashMap;

use super::VALUE_COLUMN;
use crate::diff::{Change, ChangeKind};
use crate::path::{parse_display, OwnedSeg};
use crate::side::{Side, Sides};

/// An item of the array, and the first property below it (or `None` when the
/// change is about the item itself).
struct Location {
    item: usize,
    column: Option<String>,
}

/// Where `path` is relative to the array at `array`, if it is inside it.
fn locate(path: &str, array: &[OwnedSeg]) -> Option<Location> {
    let segs = parse_display(path);
    let mut inside = segs.strip_prefix(array)?.iter();
    let OwnedSeg::Index(item) = *inside.next()? else {
        return None;
    };
    let column = inside.next().map(|seg| match seg {
        OwnedSeg::Key(k) => k.clone(),
        OwnedSeg::Index(_) => VALUE_COLUMN.to_string(),
    });
    Some(Location { item, column })
}

/// The first change of every item, and of every cell.
#[derive(Default)]
struct Touched {
    items: HashMap<usize, usize>,
    cells: HashMap<(usize, String), usize>,
}

impl Touched {
    fn add(&mut self, at: &Location, change: usize) {
        self.items.entry(at.item).or_insert(change);
        if let Some(column) = &at.column {
            let cell = (at.item, column.clone());
            self.cells.entry(cell).or_insert(change);
        }
    }
}

/// Items are numbered as in their document; the values are change indices.
#[derive(Default)]
pub(super) struct Links {
    left_to_right: HashMap<usize, usize>,
    right_to_left: HashMap<usize, usize>,
    removed: HashMap<usize, usize>,
    added: HashMap<usize, usize>,
    /// By item of the left document.
    moved: HashMap<usize, usize>,
    touched: Sides<Touched>,
}

impl Links {
    /// `paths` are the array's paths; `changes` the visible changes.
    pub(super) fn new<'c>(
        pairs: impl IntoIterator<Item = (usize, usize)>,
        paths: &Sides<Option<String>>,
        changes: impl Iterator<Item = (usize, &'c Change)>,
    ) -> Links {
        let arrays = Sides::from_fn(|side| paths[side].as_deref().map(parse_display));
        let mut links = Links::default();
        for (l, r) in pairs {
            links.pair(l, r);
        }
        for (index, change) in changes {
            let at = Sides::from_fn(|side| locate(change.path_in(side)?, arrays[side].as_ref()?));
            links.add(index, change.kind, &at);
        }
        links
    }

    fn pair(&mut self, left: usize, right: usize) {
        self.left_to_right.insert(left, right);
        self.right_to_left.insert(right, left);
    }

    fn add(&mut self, change: usize, kind: ChangeKind, at: &Sides<Option<Location>>) {
        let whole_item = |side: Side| {
            let at = at[side].as_ref()?;
            at.column.is_none().then_some(at.item)
        };
        match (kind, whole_item(Side::Left), whole_item(Side::Right)) {
            (ChangeKind::Removed, Some(l), _) => {
                self.removed.entry(l).or_insert(change);
            }
            (ChangeKind::Added, _, Some(r)) => {
                self.added.entry(r).or_insert(change);
            }
            (ChangeKind::Moved, Some(l), Some(r)) => {
                self.pair(l, r);
                self.moved.insert(l, change);
            }
            _ => {
                for side in Side::BOTH {
                    if let Some(at) = &at[side] {
                        self.touched[side].add(at, change);
                    }
                }
            }
        }
    }

    pub(super) fn right_of(&self, left: usize) -> Option<usize> {
        self.left_to_right.get(&left).copied()
    }

    pub(super) fn left_of(&self, right: usize) -> Option<usize> {
        self.right_to_left.get(&right).copied()
    }

    pub(super) fn removed(&self, left: usize) -> Option<usize> {
        self.removed.get(&left).copied()
    }

    pub(super) fn added(&self, right: usize) -> Option<usize> {
        self.added.get(&right).copied()
    }

    pub(super) fn moved(&self, left: usize) -> Option<usize> {
        self.moved.get(&left).copied()
    }

    /// The first change inside a pair of items.
    pub(super) fn changed(&self, left: usize, right: usize) -> Option<usize> {
        let first = self.touched.left.items.get(&left);
        first.or(self.touched.right.items.get(&right)).copied()
    }

    pub(super) fn cell(&self, items: Sides<Option<usize>>, column: &str) -> Option<usize> {
        Side::BOTH.into_iter().find_map(|side| {
            let cell = (items[side]?, column.to_string());
            self.touched[side].cells.get(&cell).copied()
        })
    }
}
