//! Replacing whole documents, and the way back. This is outside the editors'
//! own undo, which ends where another document begins.

use diffract_core::{Side, Sides};
use eframe::egui::Context;

use super::comparing::Pause;
use super::App;
use crate::editor::TextState;
use crate::model::{Content, Document, View};

/// Steps that are kept, and the text they may hold in all.
const MAX_STEPS: usize = 50;
const MAX_BYTES: usize = 256 << 20;

/// Whether Undo also returns to the view before.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum UndoView {
    Keep,
    Restore,
}

enum Step {
    Replace(Box<Replacement>),
    /// The two documents changed places.
    Swap,
}

/// Documents that gave way to others.
struct Replacement {
    documents: Sides<Option<Replaced>>,
    /// Set when the view should go back as well.
    view: Option<View>,
}

struct Replaced {
    document: Document,
    /// The text that took its place. Once that is edited, going back would
    /// throw the edits away.
    by: TextState,
}

impl Step {
    fn can_return(&self, side: Side, now: &Sides<Document>) -> bool {
        match self {
            Step::Replace(replacement) => replacement.can_return(side, now),
            Step::Swap => true,
        }
    }

    fn replacement(&self) -> Option<&Replacement> {
        match self {
            Step::Replace(replacement) => Some(replacement),
            Step::Swap => None,
        }
    }

    fn replacement_mut(&mut self) -> Option<&mut Replacement> {
        match self {
            Step::Replace(replacement) => Some(replacement),
            Step::Swap => None,
        }
    }
}

impl Replacement {
    fn can_return(&self, side: Side, now: &Sides<Document>) -> bool {
        let replaced = self.documents[side].as_ref();
        replaced.is_some_and(|replaced| replaced.by == now[side].editor.state())
    }

    fn is_empty(&self) -> bool {
        self.documents.left.is_none() && self.documents.right.is_none()
    }

    fn bytes(&self) -> usize {
        let documents = Side::BOTH.map(|side| self.documents[side].as_ref());
        let sizes = documents.into_iter().flatten();
        sizes.map(|replaced| replaced.document.text().len()).sum()
    }
}

/// Replacements that can be taken back or made again.
#[derive(Default)]
pub(super) struct Replacements {
    done: Vec<Step>,
    undone: Vec<Step>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Direction {
    Back,
    Forth,
}

/// What a step back or forth did.
enum Went {
    Swapped,
    /// The sides that changed, and the view to go to.
    Replaced(Vec<Side>, Option<View>),
}

impl Replacements {
    fn record(&mut self, step: Step) {
        self.undone.clear();
        self.done.push(step);
        let mut bytes = 0;
        let fits = |step: &&Step| {
            bytes += step.replacement().map_or(0, Replacement::bytes);
            bytes <= MAX_BYTES
        };
        let kept = self.done.iter().rev().take(MAX_STEPS).take_while(fits);
        let kept = kept.count().max(1);
        self.done.drain(..self.done.len() - kept);
    }

    /// The latest replacement can be taken back, at least on one side.
    pub(super) fn can_undo_latest(&self, now: &Sides<Document>) -> bool {
        let latest = self.done.last().and_then(Step::replacement);
        latest.is_some_and(|step| Side::BOTH.iter().any(|side| step.can_return(*side, now)))
    }

    /// Exchange documents with the nearest step that reaches `side`, or any
    /// side.
    fn go(
        &mut self,
        direction: Direction,
        side: Option<Side>,
        now: &mut Sides<Document>,
        view: View,
    ) -> Option<Went> {
        let (from, to) = match direction {
            Direction::Back => (&mut self.done, &mut self.undone),
            Direction::Forth => (&mut self.undone, &mut self.done),
        };
        let at = from.iter().rposition(|step| match side {
            Some(side) => step.can_return(side, now),
            None => Side::BOTH.iter().any(|side| step.can_return(*side, now)),
        })?;
        let Step::Replace(step) = &mut from[at] else {
            let swap = from.remove(at);
            to.push(swap);
            self.swap_sides(now);
            return Some(Went::Swapped);
        };
        let sides: Vec<Side> = Side::BOTH
            .into_iter()
            .filter(|side| step.can_return(*side, now))
            .collect();
        let mut back = Replacement {
            documents: Sides::new(None, None),
            view: step.view.map(|_| view),
        };
        for &side in &sides {
            if let Some(replaced) = step.documents[side].take() {
                let by = replaced.document.editor.state();
                let document = std::mem::replace(&mut now[side], replaced.document);
                back.documents[side] = Some(Replaced { document, by });
            }
        }
        let view = step.view;
        // What was edited since stays where it is.
        if step.is_empty() {
            from.remove(at);
        }
        to.push(Step::Replace(Box::new(back)));
        Some(Went::Replaced(sides, view))
    }

    /// Let the two documents change places.
    pub(super) fn swap(&mut self, now: &mut Sides<Document>) {
        self.swap_sides(now);
        self.record(Step::Swap);
    }

    fn swap_sides(&mut self, now: &mut Sides<Document>) {
        std::mem::swap(&mut now.left, &mut now.right);
        let steps = self.done.iter_mut().chain(&mut self.undone);
        for step in steps.filter_map(Step::replacement_mut) {
            std::mem::swap(&mut step.documents.left, &mut step.documents.right);
        }
    }

    /// Every document that is kept, for a save that ends after its document
    /// was replaced.
    pub(super) fn documents_mut(&mut self) -> impl Iterator<Item = &mut Document> {
        let steps = self.done.iter_mut().chain(&mut self.undone);
        let steps = steps.filter_map(Step::replacement_mut);
        let sides = steps.flat_map(|step| [&mut step.documents.left, &mut step.documents.right]);
        sides.flatten().map(|replaced| &mut replaced.document)
    }
}

impl App {
    /// Replace whole documents. The message offers a way back; it is not
    /// shown when there was nothing to go back to. Returns whether it is.
    pub(super) fn replace_documents(
        &mut self,
        ctx: &Context,
        message: impl Into<String>,
        view: UndoView,
        contents: impl IntoIterator<Item = (Side, Content)>,
    ) -> bool {
        let documents = &mut self.model.documents;
        let had_text = Side::BOTH.iter().any(|side| !documents[*side].is_blank());
        let mut step = Replacement {
            documents: Sides::new(None, None),
            view: (view == UndoView::Restore).then_some(self.model.settings.view),
        };
        for (side, content) in contents {
            let document = &mut documents[side];
            if !document.is_unsaved() && document.has_content(&content) {
                continue;
            }
            let old = std::mem::replace(document, Document::new(content));
            step.documents[side] = Some(Replaced {
                document: old,
                by: document.editor.state(),
            });
        }
        if step.is_empty() {
            self.toasts.show(message);
            return true;
        }
        self.replacements.record(Step::Replace(Box::new(step)));
        self.stop_closing();
        if had_text {
            self.toasts.show_undoable(message);
        } else {
            self.toasts.hide_undoable();
        }
        self.compare(ctx, Pause::None);
        had_text
    }

    /// Take a replacement back, or make it again. Edits made since are kept.
    pub(super) fn go_to_replaced(
        &mut self,
        ctx: &Context,
        direction: Direction,
        side: Option<Side>,
    ) {
        let view = self.model.settings.view;
        let documents = &mut self.model.documents;
        self.toasts.hide_undoable();
        let (sides, view) = match self.replacements.go(direction, side, documents, view) {
            None => return,
            Some(Went::Swapped) => {
                self.toasts.show("Documents swapped");
                self.compare(ctx, Pause::None);
                return;
            }
            Some(Went::Replaced(sides, view)) => (sides, view),
        };
        let names: Vec<&str> = sides.iter().map(|side| side.name()).collect();
        let what = match direction {
            Direction::Back => "Restored",
            Direction::Forth => "Replaced again:",
        };
        self.toasts.show(format!("{what} {}", names.join(" and ")));
        self.compare(ctx, Pause::None);
        if let Some(view) = view {
            self.set_view(view);
        }
    }

    /// The message about a replacement must not offer what Undo cannot do.
    pub(super) fn check_undo_offer(&mut self) {
        if !self.replacements.can_undo_latest(&self.model.documents) {
            self.toasts.hide_undoable();
        }
    }
}
