//! The latest finished comparison, with what the views need to draw it.

use std::collections::HashMap;
use std::sync::Arc;

use diffract_core::render::Line;
use diffract_core::table::ArrayInfo;
use diffract_core::{
    compare, ChangeKind, Document, Options, Outcome, ParseError, Session, Side, Sides,
};

use crate::code::MAX_CHARS;

/// Editor lines (from 1) that hold a difference.
pub type LineMarks = HashMap<usize, ChangeKind>;

pub struct Comparison {
    /// `None` only while it is being dropped.
    outcome: Option<Outcome>,
    pub arrays: Vec<ArrayInfo>,
    pub marks: Sides<LineMarks>,
    /// Characters in the longest drawn line of each side.
    pub widest: Sides<usize>,
    /// The field filter's text in lower case; empty without a filter.
    pub needle: String,
}

impl Comparison {
    pub fn run(left: &str, right: &str, opts: &Options) -> Arc<Comparison> {
        let outcome = compare(left, right, opts);
        let session = outcome.session.as_ref();
        let of_session = |pick: fn(&Session, Side) -> usize| {
            Sides::from_fn(|side| session.map_or(0, |s| pick(s, side)))
        };
        Arc::new(Comparison {
            arrays: session.map(Session::arrays).unwrap_or_default(),
            marks: Sides::from_fn(|side| session.map(|s| marks(s, side)).unwrap_or_default()),
            widest: of_session(widest_line),
            needle: match session {
                Some(s) if s.cmp.filtering => opts.filter_query.trim().to_lowercase(),
                _ => String::new(),
            },
            outcome: Some(outcome),
        })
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
    const MOST: usize = 50_000;
    let mut marks = LineMarks::new();
    for (change, hidden) in session.cmp.changes.iter().zip(&session.cmp.hidden) {
        if marks.len() >= MOST {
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
