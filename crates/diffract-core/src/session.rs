//! Comparing two texts, and what can be asked of the result.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::compare::Differences;
use crate::diff::{self, Display, KindCounts, Options};
use crate::groups::Groups;
use crate::json::{Node, ParseError};
use crate::render::{self, Filter, Layout};
use crate::side::{Side, Sides};
use crate::table::{self, ArrayId, Arrays, Table};
use crate::{decode, parse, patch_to_string, sort, Comparison};

/// What one input text holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Document {
    Empty,
    Invalid(ParseError),
    Valid,
}

impl Document {
    pub fn error(&self) -> Option<&ParseError> {
        match self {
            Document::Invalid(e) => Some(e),
            _ => None,
        }
    }
}

pub struct Outcome {
    pub documents: Sides<Document>,
    /// Present when both documents are valid.
    pub session: Option<Session>,
    pub elapsed: Duration,
}

/// Compare two JSON texts.
pub fn compare(left: &str, right: &str, opts: &Options) -> Outcome {
    compare_unless(&AtomicBool::new(false), left, right, opts)
        .expect("only a stopped comparison has no result")
}

/// Compare two JSON texts. Returns nothing soon after `stop` was set.
pub fn compare_unless(
    stop: &AtomicBool,
    left: &str,
    right: &str,
    opts: &Options,
) -> Option<Outcome> {
    let is_stopped = || stop.load(Ordering::Relaxed);
    let started = Instant::now();
    let (left, left_document) = read(left, opts);
    if is_stopped() {
        return None;
    }
    let (right, right_document) = read(right, opts);
    let session = match (left, right) {
        _ if is_stopped() => return None,
        (Some(left), Some(right)) => Some(Session::new(left, right, opts, stop)?),
        _ => None,
    };
    Some(Outcome {
        documents: Sides::new(left_document, right_document),
        session,
        elapsed: started.elapsed(),
    })
}

impl Outcome {
    /// The same comparison laid out in another way, without comparing again.
    pub fn displayed(&self, display: &Display) -> Outcome {
        Outcome {
            documents: self.documents.clone(),
            session: self.session.as_ref().map(|s| s.displayed(display)),
            elapsed: self.elapsed,
        }
    }
}

/// Make a parsed document ready for comparing. `before_sorting` sees it in its
/// real order.
pub(crate) fn prepare(tree: &mut Node, opts: &Options, before_sorting: impl FnOnce(&Node)) {
    if opts.decode_strings {
        decode::decode_tree(tree);
    }
    before_sorting(tree);
    // What is wrong with the rules is the same for every document.
    sort::apply(tree, &opts.sort_rules);
}

/// One parsed document, decoded and sorted as the options ask.
struct Input {
    tree: Node,
    /// With sort rules on: the document in its real order, because a patch
    /// has to apply to that.
    unsorted: Option<Node>,
}

fn read(text: &str, opts: &Options) -> (Option<Input>, Document) {
    if text.trim().is_empty() {
        return (None, Document::Empty);
    }
    let mut tree = match parse(text, opts.lenient) {
        Ok(tree) => tree,
        Err(e) => return (None, Document::Invalid(e)),
    };
    let mut unsorted = None;
    prepare(&mut tree, opts, |tree| {
        unsorted = (!opts.sort_rules.is_empty()).then(|| tree.clone());
    });
    let input = Input { tree, unsorted };
    (Some(input), Document::Valid)
}

/// A line of the inline view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InlineLine {
    /// The row of the side-by-side view it comes from.
    pub row: usize,
    /// The document it is from; `None` when both have it.
    pub only: Option<Side>,
}

/// An [`InlineLine`] as it is stored: there are millions.
struct StoredInlineLine {
    row: u32,
    only: Option<Side>,
}

struct Trees {
    /// The documents as compared (after decoding and sorting).
    compared: Sides<Node>,
    unsorted: Option<Sides<Node>>,
}

/// A finished comparison of two valid documents.
pub struct Session {
    pub cmp: Comparison,
    /// The visible differences by kind.
    pub counts: KindCounts,
    /// Differences that repeat across the items of an array.
    pub groups: Arc<Groups>,
    /// In the order of the rows.
    inline: Vec<StoredInlineLine>,
    trees: Arc<Trees>,
    opts: Options,
}

impl Session {
    fn new(left: Input, right: Input, opts: &Options, stop: &AtomicBool) -> Option<Session> {
        let found = Differences::find(&left.tree, &right.tree, opts, Some(stop));
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let trees = Trees {
            compared: Sides::new(left.tree, right.tree),
            unsorted: left
                .unsorted
                .zip(right.unsorted)
                .map(|(l, r)| Sides::new(l, r)),
        };
        Some(Session::lay_out(found, Arc::new(trees), None, opts.clone()))
    }

    fn lay_out(
        found: Differences,
        trees: Arc<Trees>,
        groups: Option<Arc<Groups>>,
        opts: Options,
    ) -> Session {
        let Sides { left, right } = &trees.compared;
        let mut cmp = found.lay_out(left, right, &opts);
        let inline = inline_lines(&cmp);
        cmp.printed.left.finish_aligning();
        cmp.printed.right.finish_aligning();
        let find = || Arc::new(Groups::find(&cmp.changes, &trees.compared));
        let groups = groups.unwrap_or_else(find);
        let visible = cmp.changes.iter().zip(&cmp.hidden);
        Session {
            counts: KindCounts::of(visible.filter(|(_, hidden)| !**hidden).map(|(c, _)| c)),
            groups,
            inline,
            trees,
            opts,
            cmp,
        }
    }

    fn displayed(&self, display: &Display) -> Session {
        let opts = Options {
            display: display.clone(),
            ..self.opts.clone()
        };
        let found = Differences::of(&self.cmp);
        Session::lay_out(found, self.trees.clone(), Some(self.groups.clone()), opts)
    }

    pub fn options(&self) -> &Options {
        &self.opts
    }

    /// The items of some array of the right document are shown in another
    /// order than it has them, next to their counterparts.
    pub fn is_lined_up(&self) -> bool {
        !self.cmp.hints.arrays.is_empty()
    }

    pub fn hidden_count(&self) -> usize {
        self.cmp.hidden.iter().filter(|hidden| **hidden).count()
    }

    /// The first line of the inline view that shows a change.
    pub fn change_inline(&self, change: usize) -> Option<usize> {
        let row = (*self.cmp.change_rows.get(change)?)?;
        Some(
            self.inline
                .partition_point(|line| (line.row as usize) < row),
        )
    }

    /// The number of lines in the inline view.
    pub fn inline_count(&self) -> usize {
        self.inline.len()
    }

    pub fn inline_line(&self, index: usize) -> Option<InlineLine> {
        self.inline.get(index).map(|line| InlineLine {
            row: line.row as usize,
            only: line.only,
        })
    }

    fn inline_lines(&self) -> impl Iterator<Item = InlineLine> + '_ {
        (0..self.inline_count()).filter_map(|index| self.inline_line(index))
    }

    /// One document as displayed: laid out, and filtered when a field filter
    /// is on. Strings that were decoded for the comparison stay strings, so
    /// this is the document's own data.
    pub fn shown_text(&self, side: Side) -> String {
        let tree = &self.trees.compared[side];
        let filter = self.cmp.filtering.then(|| {
            Filter::build(
                tree,
                &self.opts.display.filter_query,
                self.opts.display.filter_mode,
            )
        });
        let layout = Layout {
            indent: self.opts.display.indent,
            sort_keys: self.opts.display.sort_keys,
            hints: (side == Side::Right).then_some(&self.cmp.hints),
            filter: filter.as_ref(),
            raw: true,
        };
        render::print(tree, &layout, None).into_text()
    }

    /// JSON Patch that turns the real Original into the Modified.
    pub fn patch(&self) -> String {
        match &self.trees.unsorted {
            Some(real) => {
                let (cmp, _) = diff::Cmp::new(&self.opts);
                patch_to_string(&diff::diff(&real.left, &real.right, &cmp).patch)
            }
            None => patch_to_string(&self.cmp.patch),
        }
    }

    /// The whole aligned diff as text (for export).
    pub fn inline_text(&self) -> String {
        let mut text = String::new();
        for line in self.inline_lines() {
            let side = line.only.unwrap_or(Side::Right);
            let Some(printed) = self.line(line.row, side) else {
                continue;
            };
            text.push(match (line.only, printed.owner.change()) {
                (Some(Side::Left), Some(_)) => '-',
                (Some(Side::Right), Some(_)) => '+',
                _ => ' ',
            });
            text.push(' ');
            text.push_str(printed.text);
            text.push('\n');
        }
        text
    }

    /// One document's line in a row, if it has one there.
    pub fn line(&self, row: usize, side: Side) -> Option<render::Line<'_>> {
        let number = self.line_number(row, side)?;
        self.cmp.printed[side].line(number)
    }

    /// The number (from 0) of one document's line in a row.
    pub fn line_number(&self, row: usize, side: Side) -> Option<usize> {
        self.cmp.rows.get(row)?.line(side)
    }

    /// The largest arrays of objects in either document.
    pub fn arrays(&self) -> Arrays {
        const MOST: usize = 500;
        table::arrays(&self.trees.compared, &self.cmp.array_paths, MOST)
    }

    pub fn table(&self, id: &ArrayId) -> Option<Table> {
        table::build(&self.trees.compared, &self.opts, &self.cmp, id)
    }
}

fn inline_lines(cmp: &Comparison) -> Vec<StoredInlineLine> {
    let printed = &cmp.printed;
    let mut lines = Vec::with_capacity(cmp.rows.len() + cmp.rows.len() / 8);
    for (index, row) in cmp.rows.iter().enumerate() {
        let index = u32::try_from(index).expect("row numbers fit a u32");
        let mut push = |only| lines.push(StoredInlineLine { row: index, only });
        match (row.line(Side::Left), row.line(Side::Right)) {
            (Some(l), Some(r)) if printed.left.is_same_line(l, &printed.right, r) => push(None),
            (left, right) => {
                if left.is_some() {
                    push(Some(Side::Left));
                }
                if right.is_some() {
                    push(Some(Side::Right));
                }
            }
        }
    }
    lines.shrink_to_fit();
    lines
}
