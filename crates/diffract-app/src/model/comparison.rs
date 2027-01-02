//! The latest finished comparison, with what the views need to draw it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use diffract_core::render::Line;
use diffract_core::table::Arrays;
use diffract_core::{
    compare_unless, ChangeKind, Document, Options, Outcome, ParseError, Session, Side, Sides,
};

use crate::code::MAX_CHARS;
use crate::editor::TextState;

/// Lines marked in an editor at most.
pub const MOST_MARKS: usize = 50_000;

/// Editor lines (from 1) that hold a difference.
pub type LineMarks = HashMap<usize, ChangeKind>;

/// Names a set of differences. The same documents compared in the same way
/// keep it, however they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ComparisonId(u64);

/// Names one difference. In another comparison it means nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeId {
    comparison: ComparisonId,
    index: usize,
}

/// What is compared, and how.
#[derive(Debug, Clone, PartialEq)]
pub struct Inputs {
    pub texts: Sides<TextState>,
    pub options: Options,
}

pub struct Comparison {
    id: ComparisonId,
    inputs: Inputs,
    /// `None` only while it is being dropped.
    outcome: Option<Outcome>,
    pub arrays: Arc<Arrays>,
    pub marks: Sides<LineMarks>,
    /// Characters in the longest drawn line of each side.
    pub widest: Sides<usize>,
    /// The field filter's text in lower case; empty without a filter.
    pub needle: String,
}

impl ComparisonId {
    fn new() -> ComparisonId {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        ComparisonId(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

impl Comparison {
    /// Compare the texts that `inputs` names. Returns nothing soon after
    /// `stop` was set.
    pub fn run(
        stop: &AtomicBool,
        left: &str,
        right: &str,
        inputs: Inputs,
    ) -> Option<Arc<Comparison>> {
        let outcome = compare_unless(stop, left, right, &inputs.options)?;
        let arrays = outcome.session.as_ref().map(Session::arrays);
        let arrays = arrays.unwrap_or(Arrays {
            listed: Vec::new(),
            total: 0,
        });
        let id = ComparisonId::new();
        Some(Comparison::new(id, inputs, outcome, Arc::new(arrays)))
    }

    /// `inputs` ask for the same comparison, maybe shown in another way.
    pub fn can_show(&self, inputs: &Inputs) -> bool {
        self.inputs.texts == inputs.texts && self.inputs.options.compares_like(&inputs.options)
    }

    /// The same comparison shown as `inputs` ask.
    pub fn shown_as(&self, inputs: Inputs) -> Arc<Comparison> {
        let outcome = self.outcome().displayed(&inputs.options.display);
        Comparison::new(self.id, inputs, outcome, self.arrays.clone())
    }

    fn new(
        id: ComparisonId,
        inputs: Inputs,
        outcome: Outcome,
        arrays: Arc<Arrays>,
    ) -> Arc<Comparison> {
        let session = outcome.session.as_ref();
        let of_session = |pick: fn(&Session, Side) -> usize| {
            Sides::from_fn(|side| session.map_or(0, |s| pick(s, side)))
        };
        let query = &inputs.options.display.filter_query;
        Arc::new(Comparison {
            id,
            arrays,
            marks: Sides::from_fn(|side| session.map(|s| marks(s, side)).unwrap_or_default()),
            widest: of_session(widest_line),
            needle: match session {
                Some(s) if s.cmp.filtering => query.trim().to_lowercase(),
                _ => String::new(),
            },
            inputs,
            outcome: Some(outcome),
        })
    }

    pub fn change_id(&self, index: usize) -> ChangeId {
        ChangeId {
            comparison: self.id,
            index,
        }
    }

    /// Where a difference is in this comparison.
    pub fn index_of(&self, change: ChangeId) -> Option<usize> {
        (change.comparison == self.id).then_some(change.index)
    }

    pub fn has_same_changes(&self, other: &Comparison) -> bool {
        self.id == other.id
    }

    pub fn outcome(&self) -> &Outcome {
        self.outcome
            .as_ref()
            .expect("the outcome is only taken when dropping")
    }

    /// Present when both documents are valid.
    pub fn session(&self) -> Option<&Session> {
        self.outcome().session.as_ref()
    }

    pub fn error(&self, side: Side) -> Option<&ParseError> {
        self.outcome().documents[side].error()
    }

    pub fn is_empty(&self, side: Side) -> bool {
        matches!(self.outcome().documents[side], Document::Empty)
    }
}

impl Drop for Comparison {
    /// Deeply nested documents need a large stack even to be dropped, and
    /// dropping large ones takes a while.
    fn drop(&mut self) {
        let outcome = self.outcome.take();
        let elsewhere = std::thread::Builder::new().stack_size(256 << 20);
        // Without a thread the closure is dropped right here, which is fine
        // for all but extreme documents.
        let _ = elsewhere.spawn(move || drop(outcome));
    }
}

fn marks(session: &Session, side: Side) -> LineMarks {
    let mut marks = LineMarks::new();
    for (change, hidden) in session.cmp.changes.iter().zip(&session.cmp.hidden) {
        if marks.len() >= MOST_MARKS {
            break;
        }
        if let Some(span) = change.span_in(side).filter(|_| !hidden) {
            marks.entry(span.line as usize).or_insert(change.kind);
        }
    }
    marks
}

fn widest_line(session: &Session, side: Side) -> usize {
    let width = |line: Line| match line.text.len() {
        // Counting characters of huge lines is pointless: they are cut.
        bytes if bytes > MAX_CHARS * 4 => MAX_CHARS + 40,
        _ => line.text.chars().count().min(MAX_CHARS + 40) + badge_width(line),
    };
    session.cmp.printed[side]
        .lines()
        .map(width)
        .max()
        .unwrap_or(0)
}

fn badge_width(line: Line) -> usize {
    const BADGE: usize = 18;
    if line.decoded.is_some() {
        BADGE
    } else {
        0
    }
}
