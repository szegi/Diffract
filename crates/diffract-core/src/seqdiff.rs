//! Sequence diff over hashed items (Myers O(ND), with a patience-style
//! fallback that keeps very large or very different inputs fast).

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Equal(usize, usize),
    Delete(usize),
    Insert(usize),
}

impl Op {
    /// The same for items that follow others.
    pub(crate) fn moved_by(self, left: usize, right: usize) -> Op {
        match self {
            Op::Equal(i, j) => Op::Equal(i + left, j + right),
            Op::Delete(i) => Op::Delete(i + left),
            Op::Insert(j) => Op::Insert(j + right),
        }
    }
}

/// Edit distance beyond which plain Myers gives way to anchoring.
const MYERS_MAX_D: usize = 2000;

/// Edit distance of one step where there are no anchors.
const STEP_MAX_D: usize = 256;

pub fn diff(a: &[u64], b: &[u64]) -> Vec<Op> {
    let mut out = Vec::with_capacity(a.len().max(b.len()));
    diff_rec(a, b, 0, 0, &mut out, 0);
    out
}

/// Compare `n` with `m` items, asking for each pair whether they are equal.
/// `None` when they differ in too many places for that.
pub fn diff_by(n: usize, m: usize, are_equal: impl FnMut(usize, usize) -> bool) -> Option<Vec<Op>> {
    myers_by(n, m, MYERS_MAX_D, are_equal)
}

fn diff_rec(a: &[u64], b: &[u64], ao: usize, bo: usize, out: &mut Vec<Op>, depth: usize) {
    // Common prefix.
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        out.push(Op::Equal(ao + pre, bo + pre));
        pre += 1;
    }
    let a = &a[pre..];
    let b = &b[pre..];
    let (ao, bo) = (ao + pre, bo + pre);
    // Common suffix (emitted at the end).
    let mut suf = 0;
    while suf < a.len() && suf < b.len() && a[a.len() - 1 - suf] == b[b.len() - 1 - suf] {
        suf += 1;
    }
    let am = &a[..a.len() - suf];
    let bm = &b[..b.len() - suf];

    if am.is_empty() {
        out.extend((0..bm.len()).map(|j| Op::Insert(bo + j)));
    } else if bm.is_empty() {
        out.extend((0..am.len()).map(|i| Op::Delete(ao + i)));
    } else if let Some(ops) = myers(am, bm, MYERS_MAX_D) {
        out.extend(ops.into_iter().map(|op| op.moved_by(ao, bo)));
    } else {
        let anchors = if depth < 8 {
            patience_anchors(am, bm)
        } else {
            Vec::new()
        };
        if anchors.is_empty() {
            let known: HashSet<u64> = am.iter().copied().collect();
            if bm.iter().any(|hash| known.contains(hash)) {
                let start = out.len();
                myers_in_steps(am, bm, out);
                for op in &mut out[start..] {
                    *op = op.moved_by(ao, bo);
                }
            } else {
                out.extend((0..am.len()).map(|i| Op::Delete(ao + i)));
                out.extend((0..bm.len()).map(|j| Op::Insert(bo + j)));
            }
        } else {
            let (mut pi, mut pj) = (0, 0);
            for (i, j) in anchors {
                diff_rec(&am[pi..i], &bm[pj..j], ao + pi, bo + pj, out, depth + 1);
                out.push(Op::Equal(ao + i, bo + j));
                pi = i + 1;
                pj = j + 1;
            }
            diff_rec(&am[pi..], &bm[pj..], ao + pi, bo + pj, out, depth + 1);
        }
    }

    for s in 0..suf {
        out.push(Op::Equal(ao + a.len() - suf + s, bo + b.len() - suf + s));
    }
}

/// Classic greedy Myers. Returns `None` if the edit distance exceeds `max_d`.
fn myers(a: &[u64], b: &[u64], max_d: usize) -> Option<Vec<Op>> {
    myers_by(a.len(), b.len(), max_d, |i, j| a[i] == b[j])
}

/// The same for `n` and `m` items that cannot be compared by their hashes.
fn myers_by(
    n: usize,
    m: usize,
    max_d: usize,
    are_equal: impl FnMut(usize, usize) -> bool,
) -> Option<Vec<Op>> {
    let found = search(n, m, max_d, are_equal);
    (found.end == (n, m)).then(|| found.ops())
}

/// Myers again and again, each time as far as it gets within a few edits. Not
/// minimal, but close, and the time grows only with the length.
fn myers_in_steps(a: &[u64], b: &[u64], out: &mut Vec<Op>) {
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        let (rest_a, rest_b) = (&a[i..], &b[j..]);
        let found = search(rest_a.len(), rest_b.len(), STEP_MAX_D, |x, y| {
            rest_a[x] == rest_b[y]
        });
        out.extend(found.ops().into_iter().map(|op| op.moved_by(i, j)));
        i += found.end.0;
        j += found.end.1;
    }
}

/// How far a search came.
struct Found {
    /// Per number of edits: the furthest place on each diagonal before it.
    trace: Vec<Vec<i64>>,
    end: (usize, usize),
}

/// Stops at the end of both, or at the furthest place that `max_d` edits
/// lead to.
fn search(
    n: usize,
    m: usize,
    max_d: usize,
    mut are_equal: impl FnMut(usize, usize) -> bool,
) -> Found {
    let limit = (n + m).min(max_d);
    let (n, m) = (n as i64, m as i64);
    let offset = limit as i64 + 1;
    let mut v = vec![0i64; 2 * limit + 3];
    let mut trace: Vec<Vec<i64>> = Vec::new();
    let mut furthest = (0, 0);
    for d in 0..=limit as i64 {
        // Snapshot of v[-d..=d] before this step.
        trace.push(v[(offset - d) as usize..=(offset + d) as usize].to_vec());
        furthest = (0, 0);
        let mut k = -d;
        while k <= d {
            let idx = (offset + k) as usize;
            let mut x = if k == -d || (k != d && v[idx - 1] < v[idx + 1]) {
                v[idx + 1]
            } else {
                v[idx - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && are_equal(x as usize, y as usize) {
                x += 1;
                y += 1;
            }
            v[idx] = x;
            if x <= n && y <= m && x + y > furthest.0 + furthest.1 {
                furthest = (x, y);
            }
            if x >= n && y >= m {
                break;
            }
            k += 2;
        }
        if furthest == (n, m) {
            break;
        }
    }
    Found {
        trace,
        end: (furthest.0 as usize, furthest.1 as usize),
    }
}

impl Found {
    /// The edits that lead to the end.
    fn ops(&self) -> Vec<Op> {
        let mut ops = Vec::new();
        let (mut x, mut y) = (self.end.0 as i64, self.end.1 as i64);
        for (d, snap) in self.trace.iter().enumerate().rev() {
            let d = d as i64;
            let get = |k: i64| snap[(k + d) as usize];
            let k = x - y;
            let prev_k = if k == -d || (k != d && get(k - 1) < get(k + 1)) {
                k + 1
            } else {
                k - 1
            };
            let (prev_x, prev_y) = if d == 0 {
                (0, 0)
            } else {
                (get(prev_k), get(prev_k) - prev_k)
            };
            while x > prev_x && y > prev_y {
                ops.push(Op::Equal((x - 1) as usize, (y - 1) as usize));
                x -= 1;
                y -= 1;
            }
            if d > 0 {
                if x == prev_x {
                    ops.push(Op::Insert((y - 1) as usize));
                } else {
                    ops.push(Op::Delete((x - 1) as usize));
                }
            }
            x = prev_x;
            y = prev_y;
        }
        ops.reverse();
        ops
    }
}

/// Lines that occur exactly once on both sides, kept in a common
/// increasing order (longest increasing subsequence).
fn patience_anchors(a: &[u64], b: &[u64]) -> Vec<(usize, usize)> {
    let mut counts: HashMap<u64, (u32, u32, usize, usize)> = HashMap::new();
    for (i, h) in a.iter().enumerate() {
        let e = counts.entry(*h).or_insert((0, 0, 0, 0));
        e.0 += 1;
        e.2 = i;
    }
    for (j, h) in b.iter().enumerate() {
        if let Some(e) = counts.get_mut(h) {
            e.1 += 1;
            e.3 = j;
        }
    }
    let mut pairs: Vec<(usize, usize)> = counts
        .values()
        .filter(|e| e.0 == 1 && e.1 == 1)
        .map(|e| (e.2, e.3))
        .collect();
    pairs.sort_unstable();
    // LIS on j.
    let mut tails: Vec<usize> = Vec::new(); // index into pairs
    let mut prev: Vec<usize> = vec![usize::MAX; pairs.len()];
    for (pi, &(_, j)) in pairs.iter().enumerate() {
        let pos = tails.partition_point(|&t| pairs[t].1 < j);
        if pos > 0 {
            prev[pi] = tails[pos - 1];
        }
        if pos == tails.len() {
            tails.push(pi);
        } else {
            tails[pos] = pi;
        }
    }
    let mut out = Vec::new();
    let mut cur = tails.last().copied();
    while let Some(c) = cur {
        out.push(pairs[c]);
        cur = if prev[c] == usize::MAX {
            None
        } else {
            Some(prev[c])
        };
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(s: &str) -> Vec<u64> {
        s.bytes().map(|b| b as u64).collect()
    }

    fn apply(a: &[u64], b: &[u64], ops: &[Op]) -> (Vec<u64>, Vec<u64>) {
        let mut ra = Vec::new();
        let mut rb = Vec::new();
        let (mut ei, mut ej) = (0, 0);
        for op in ops {
            match *op {
                Op::Equal(i, j) => {
                    assert_eq!(i, ei);
                    assert_eq!(j, ej);
                    assert_eq!(a[i], b[j]);
                    ra.push(a[i]);
                    rb.push(b[j]);
                    ei += 1;
                    ej += 1;
                }
                Op::Delete(i) => {
                    assert_eq!(i, ei);
                    ra.push(a[i]);
                    ei += 1;
                }
                Op::Insert(j) => {
                    assert_eq!(j, ej);
                    rb.push(b[j]);
                    ej += 1;
                }
            }
        }
        (ra, rb)
    }

    #[test]
    fn small_diffs_are_minimal_and_valid() {
        for (a, b) in [
            ("abcabba", "cbabac"),
            ("", "abc"),
            ("abc", ""),
            ("same", "same"),
            ("abcdef", "abXdef"),
        ] {
            let (a, b) = (h(a), h(b));
            let ops = diff(&a, &b);
            let (ra, rb) = apply(&a, &b, &ops);
            assert_eq!(ra, a);
            assert_eq!(rb, b);
        }
        let ops = diff(&h("abcabba"), &h("cbabac"));
        let edits = ops.iter().filter(|o| !matches!(o, Op::Equal(..))).count();
        assert_eq!(edits, 5);
    }

    #[test]
    fn a_shifted_repetitive_sequence_stays_aligned() {
        let mut seed = 7u64;
        let mut random = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % n
        };
        let a: Vec<u64> = (0..20_000).map(|_| random(5)).collect();
        let mut b = a.clone();
        for _ in 0..1100 {
            let at = random(20_000) as usize;
            b[at] = 5 + random(5);
        }
        b.insert(40, 9);
        let ops = diff(&a, &b);
        assert_eq!(apply(&a, &b, &ops), (a.clone(), b.clone()));
        let count = |wanted: fn(&Op) -> bool| ops.iter().filter(|op| wanted(op)).count();
        let equal = count(|op| matches!(op, Op::Equal(..)));
        assert!(equal > 18_500, "{equal}");
    }

    #[test]
    fn large_different_inputs_fall_back() {
        let a: Vec<u64> = (0..20000).collect();
        let b: Vec<u64> = (0..20000)
            .map(|i| if i % 3 == 0 { i + 1_000_000 } else { i })
            .collect();
        let ops = diff(&a, &b);
        let (ra, rb) = apply(&a, &b, &ops);
        assert_eq!(ra, a);
        assert_eq!(rb, b);
        let eq = ops.iter().filter(|o| matches!(o, Op::Equal(..))).count();
        assert!(eq > 12000, "anchoring kept {} equal lines", eq);
    }
}
