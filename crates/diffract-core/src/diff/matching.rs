//! Pairing equal items of two lists whose order does not count.
//!
//! With a number tolerance this is more than looking hashes up: 1.0 may equal
//! 1.1, and 1.1 may equal 1.2, so which pairs are made decides how many.

use std::cmp::Ordering;
use std::collections::{HashMap, VecDeque};
use std::ops::Range;

use super::members::Members;
use super::Cmp;
use crate::json::{Decimal, Node, Value};
use crate::path::Seg;

/// Items looked at for each one, so that long runs of almost the same item
/// stay fast.
const MAX_CANDIDATES: usize = 1000;

/// Comparisons made to improve pairs that were found.
const MAX_IMPROVING: usize = 1_000_000;

pub(super) struct Matcher<'m, 'o, 'a, 'b> {
    pub(super) cmp: &'m Cmp<'o>,
    pub(super) left: &'a [Node],
    pub(super) right: &'b [Node],
    /// The paths of both lists.
    pub(super) left_path: Vec<Seg<'a>>,
    pub(super) right_path: Vec<Seg<'b>>,
}

type Pairs = Vec<(usize, usize)>;

impl<'a, 'b> Matcher<'_, '_, 'a, 'b> {
    fn are_equal(&mut self, i: usize, j: usize) -> bool {
        self.left_path.push(Seg::Index(i));
        self.right_path.push(Seg::Index(j));
        let (l, r) = (&self.left[i], &self.right[j]);
        let paths = (&mut self.left_path, &mut self.right_path);
        let equal = self.cmp.equal(l, r, paths.0, paths.1);
        self.left_path.pop();
        self.right_path.pop();
        equal
    }

    fn left_hash(&mut self, i: usize, exact: bool) -> u64 {
        self.left_path.push(Seg::Index(i));
        let item = &self.left[i];
        let hash = self.cmp.hash_with(item, &mut self.left_path, exact);
        self.left_path.pop();
        hash
    }

    fn right_hash(&mut self, j: usize, exact: bool) -> u64 {
        self.right_path.push(Seg::Index(j));
        let item = &self.right[j];
        let hash = self.cmp.hash_with(item, &mut self.right_path, exact);
        self.right_path.pop();
        hash
    }

    /// Every one of these items has an equal partner.
    pub(super) fn all_pair(&mut self, left: &[usize], right: &[usize]) -> bool {
        if left.len() != right.len() {
            return false;
        }
        // Cheaper, and tells most lists apart.
        let exact = !self.cmp.has_tolerance();
        let mut hashes: Vec<u64> = left.iter().map(|&i| self.left_hash(i, exact)).collect();
        let mut others: Vec<u64> = right.iter().map(|&j| self.right_hash(j, exact)).collect();
        hashes.sort_unstable();
        others.sort_unstable();
        hashes == others && self.pairs(left, right).len() == left.len()
    }

    /// Pair equal items, each at most once.
    pub(super) fn pairs(&mut self, left: &[usize], right: &[usize]) -> Pairs {
        let exact = self.exact_pairs(left, right);
        if !self.cmp.has_tolerance() || exact.len() == left.len().min(right.len()) {
            return exact;
        }
        // Equal items have the same hash when numbers are left out of it.
        let mut groups: HashMap<u64, Group> = HashMap::new();
        for &i in left {
            groups
                .entry(self.left_hash(i, false))
                .or_default()
                .left
                .push(i);
        }
        for &j in right {
            let hash = self.right_hash(j, false);
            if let Some(group) = groups.get_mut(&hash) {
                group.right.push(j);
            }
        }
        let partners: HashMap<usize, usize> = exact.into_iter().collect();
        let mut pairs = Vec::new();
        for mut group in groups.into_values() {
            let partner = |i: &usize| Some((*i, *partners.get(i)?));
            group.exact = group.left.iter().filter_map(partner).collect();
            pairs.extend(self.close_pairs(group));
        }
        pairs.sort_unstable();
        pairs
    }

    /// Items that are the same to the last digit, the first ones first.
    fn exact_pairs(&mut self, left: &[usize], right: &[usize]) -> Pairs {
        let mut waiting: HashMap<u64, VecDeque<usize>> = HashMap::new();
        for &j in right {
            let hash = self.right_hash(j, true);
            waiting.entry(hash).or_default().push_back(j);
        }
        let mut pairs = Vec::new();
        for &i in left {
            let hash = self.left_hash(i, true);
            let Some(candidates) = waiting.get_mut(&hash) else {
                continue;
            };
            let mut looked_at = candidates.iter().take(MAX_CANDIDATES);
            let equal = looked_at.position(|&j| self.are_equal(i, j));
            if let Some(j) = equal.and_then(|at| candidates.remove(at)) {
                pairs.push((i, j));
            }
        }
        pairs
    }

    fn close_pairs(&mut self, group: Group) -> Pairs {
        if group.exact.len() == group.left.len().min(group.right.len()) {
            return group.exact;
        }
        if let Some(pairs) = self.number_pairs(&group) {
            return pairs;
        }
        let left = self.by_sum(&group.left, |m, i| m.left_sum(i));
        let right = self.by_sum(&group.right, |m, j| m.right_sum(j));
        Matching::new(left, right, &group.exact).complete(|i, j| self.are_equal(i, j))
    }

    /// For plain numbers: going through both in order finds the most pairs.
    fn number_pairs(&self, group: &Group) -> Option<Pairs> {
        let sorted = |items: &'a [Node], list: &[usize]| numbers_in_order(items, list);
        let left = sorted(self.left, &group.left)?;
        let right = numbers_in_order(self.right, &group.right)?;
        let walk = |skip: &dyn Fn(usize, usize) -> (bool, bool)| {
            let (mut p, mut q) = (0, 0);
            let mut pairs = Vec::new();
            while let (Some((a, i)), Some((b, j))) = (left.get(p), right.get(q)) {
                let skipped = skip(*i, *j);
                if skipped.0 || skipped.1 {
                    p += usize::from(skipped.0);
                    q += usize::from(skipped.1);
                } else if self.are_close(*i, *j) {
                    pairs.push((*i, *j));
                    (p, q) = (p + 1, q + 1);
                } else if a.cmp(b) == Ordering::Less {
                    p += 1;
                } else {
                    q += 1;
                }
            }
            pairs
        };
        let most = walk(&|_, _| (false, false));
        // The same number pairs with itself, if that costs no pair.
        let (lefts, rights): (Vec<usize>, Vec<usize>) = group.exact.iter().copied().unzip();
        let (lefts, rights) = (to_set(lefts), to_set(rights));
        let mut nicer = walk(&|i, j| (lefts.contains(&i), rights.contains(&j)));
        nicer.extend(&group.exact);
        Some(if nicer.len() == most.len() {
            nicer
        } else {
            most
        })
    }

    fn are_close(&self, i: usize, j: usize) -> bool {
        match (&self.left[i].value, &self.right[j].value) {
            (Value::Number(a), Value::Number(b)) => self.cmp.num_eq(a, b),
            _ => false,
        }
    }

    fn by_sum(&mut self, list: &[usize], sum: impl Fn(&mut Self, usize) -> Sum) -> Vec<Item> {
        let mut items: Vec<Item> = Vec::with_capacity(list.len());
        for &index in list {
            let Sum { value, size, count } = sum(self, index);
            // Equal items have sums that are no further apart than this.
            let slack = count * (self.cmp.o.number_tolerance + 2.0 * f64::EPSILON * size);
            let is_known = value.is_finite() && slack.is_finite();
            items.push(Item {
                index,
                sum: if is_known { value } else { 0.0 },
                slack: if is_known { slack } else { f64::INFINITY },
            });
        }
        items.sort_by(|a, b| a.sum.total_cmp(&b.sum));
        items
    }

    fn left_sum(&mut self, i: usize) -> Sum {
        self.left_path.push(Seg::Index(i));
        let mut sum = Sum::default();
        sum.add(self.cmp, &self.left[i], &mut self.left_path);
        self.left_path.pop();
        sum
    }

    fn right_sum(&mut self, j: usize) -> Sum {
        self.right_path.push(Seg::Index(j));
        let mut sum = Sum::default();
        sum.add(self.cmp, &self.right[j], &mut self.right_path);
        self.right_path.pop();
        sum
    }
}

/// Items that could be equal as far as their hashes tell.
#[derive(Default)]
struct Group {
    left: Vec<usize>,
    right: Vec<usize>,
    exact: Pairs,
}

fn to_set(list: Vec<usize>) -> std::collections::HashSet<usize> {
    list.into_iter().collect()
}

/// `None` when they are not all numbers. (Numbers share one hash, so one
/// tells for the group.)
fn numbers_in_order(items: &[Node], list: &[usize]) -> Option<Vec<(Decimal, usize)>> {
    let number = |&i: &usize| match &items[i].value {
        Value::Number(number) if items[i].decoded.is_none() => Some((number.decimal(), i)),
        _ => None,
    };
    let mut numbers: Vec<_> = list.iter().map(number).collect::<Option<_>>()?;
    numbers.sort();
    Some(numbers)
}

/// All numbers in an item added up.
#[derive(Default)]
struct Sum {
    value: f64,
    /// The same without signs, for how much rounding there may be.
    size: f64,
    count: f64,
}

impl Sum {
    fn add<'n>(&mut self, cmp: &Cmp, node: &'n Node, path: &mut Vec<Seg<'n>>) {
        let mut inside = |seg: Seg<'n>, node: &'n Node| {
            path.push(seg);
            if cmp.ign.is_empty() || !cmp.ignored(path) {
                self.add(cmp, node, path);
            }
            path.pop();
        };
        match &node.value {
            Value::Number(number) => {
                self.value += number.value;
                self.size += number.value.abs();
                self.count += 1.0;
            }
            Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    inside(Seg::Index(i), item);
                }
            }
            Value::Object(members) => {
                for (_, member) in Members::new(members).iter() {
                    inside(Seg::Key(&member.key), &member.node);
                }
            }
            _ => {}
        }
    }
}

struct Item {
    index: usize,
    sum: f64,
    slack: f64,
}

/// A one-to-one pairing that is made as large as possible. Items are named by
/// their position in `left` and `right`, which are sorted by their sums.
struct Matching {
    left: Vec<Item>,
    right: Vec<Item>,
    /// The largest slack there is.
    slack: f64,
    partner: Vec<Option<usize>>,
    owner: Vec<Option<usize>>,
    /// For every right item, a later one (or itself) that may be free, with
    /// none free in between.
    next_free: Vec<usize>,
}

impl Matching {
    fn new(left: Vec<Item>, right: Vec<Item>, pairs: &[(usize, usize)]) -> Matching {
        let place = |items: &[Item]| -> HashMap<usize, usize> {
            items
                .iter()
                .enumerate()
                .map(|(at, i)| (i.index, at))
                .collect()
        };
        let (left_at, right_at) = (place(&left), place(&right));
        let slacks = left.iter().chain(&right).map(|item| item.slack);
        let mut matching = Matching {
            slack: slacks.fold(0.0, f64::max),
            partner: vec![None; left.len()],
            owner: vec![None; right.len()],
            next_free: (0..=right.len()).collect(),
            left,
            right,
        };
        for (i, j) in pairs {
            matching.pair(left_at[i], right_at[j]);
        }
        matching
    }

    fn pair(&mut self, p: usize, q: usize) {
        self.partner[p] = Some(q);
        self.owner[q] = Some(p);
        self.next_free[q] = q + 1;
    }

    fn free_from(&mut self, q: usize) -> usize {
        let mut free = q;
        while self.next_free[free] != free {
            free = self.next_free[free];
        }
        let mut at = q;
        while at != free {
            at = std::mem::replace(&mut self.next_free[at], free);
        }
        free
    }

    /// The right items whose sums are near enough.
    fn window(&self, p: usize) -> Range<usize> {
        let sum = self.left[p].sum;
        let from = self.right.partition_point(|r| r.sum < sum - self.slack);
        let to = self.right.partition_point(|r| r.sum <= sum + self.slack);
        from..to
    }

    fn complete(mut self, mut are_equal: impl FnMut(usize, usize) -> bool) -> Pairs {
        for p in 0..self.left.len() {
            if self.partner[p].is_some() {
                continue;
            }
            let window = self.window(p);
            let mut q = self.free_from(window.start);
            for _ in 0..MAX_CANDIDATES {
                if q >= window.end {
                    break;
                }
                if are_equal(self.left[p].index, self.right[q].index) {
                    self.pair(p, q);
                    break;
                }
                q = self.free_from(q + 1);
            }
        }
        self.improve(are_equal);
        let pairs = self.partner.iter().enumerate();
        pairs
            .filter_map(|(p, q)| Some((self.left[p].index, self.right[(*q)?].index)))
            .collect()
    }

    /// Give lone items a partner by giving that one's partner another.
    fn improve(&mut self, mut are_equal: impl FnMut(usize, usize) -> bool) {
        let mut budget = MAX_IMPROVING;
        // Per right item: the search that reached it last, and from where.
        let mut reached = vec![(usize::MAX, 0); self.right.len()];
        for start in 0..self.left.len() {
            if self.partner[start].is_some() {
                continue;
            }
            let mut queue = VecDeque::from([start]);
            'search: while let Some(p) = queue.pop_front() {
                for q in self.window(p) {
                    if reached[q].0 == start {
                        continue;
                    }
                    if budget == 0 {
                        return;
                    }
                    budget -= 1;
                    if !are_equal(self.left[p].index, self.right[q].index) {
                        continue;
                    }
                    reached[q] = (start, p);
                    match self.owner[q] {
                        Some(owner) => queue.push_back(owner),
                        None => {
                            self.shift_along(&reached, start, q);
                            break 'search;
                        }
                    }
                }
            }
        }
    }

    /// Hand partners on along the path that led from `start` to the free `q`.
    fn shift_along(&mut self, reached: &[(usize, usize)], start: usize, mut q: usize) {
        loop {
            let p = reached[q].1;
            let previous = self.partner[p];
            self.pair(p, q);
            match previous {
                Some(previous) if p != start => q = previous,
                _ => return,
            }
        }
    }
}
