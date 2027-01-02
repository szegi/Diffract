//! A plain text editor for large documents. It lays out only the lines on
//! screen, where egui's own text editor lays out the whole text.

mod buffer;
mod commands;
mod history;
mod input;
mod layout;
mod state;
mod view;

use std::ops::Range;

use diffract_core::ChangeKind;

use crate::widgets::Scroll;
use buffer::Buffer;
use history::{Edit, History};
pub use state::TextState;
pub use view::EditorLook;

pub const ROW: f32 = 20.0;

/// The caret (`head`) and the other end of the selection, as byte offsets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cursor {
    pub anchor: usize,
    pub head: usize,
}

impl Cursor {
    pub fn at(at: usize) -> Cursor {
        Cursor {
            anchor: at,
            head: at,
        }
    }

    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}

/// Highlighted lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Band {
    pub lines: Range<usize>,
    /// `None` marks a syntax error.
    pub kind: Option<ChangeKind>,
}

/// What to bring into view when the editor is drawn next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reveal {
    /// Scroll as little as possible.
    Caret,
    /// Leave room above it.
    CaretWithContext,
}

/// A whole new text. Making one takes time for large texts, and can be done on
/// any thread.
pub struct Rewrite {
    buffer: Buffer,
    text: String,
}

impl Rewrite {
    pub fn new(text: String) -> Rewrite {
        Rewrite {
            buffer: Buffer::new(text.clone()),
            text,
        }
    }
}

#[derive(Default)]
pub struct Editor {
    buffer: Buffer,
    cursor: Cursor,
    /// Where the caret wants to be when it moves up and down.
    wanted_x: Option<f32>,
    history: History,
    scroll: Scroll,
    band: Option<Band>,
    reveal: Option<Reveal>,
    wants_focus: bool,
    /// Text an input method is still composing.
    composing: String,
    beyond: Option<Beyond>,
}

/// Undo or redo was asked for, and the editor has nothing left to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beyond {
    Undo,
    Redo,
}

impl Editor {
    pub fn new(text: String) -> Editor {
        Editor {
            buffer: Buffer::new(text),
            ..Editor::default()
        }
    }

    pub fn text(&self) -> &str {
        self.buffer.text()
    }

    pub fn line_count(&self) -> usize {
        if self.buffer.len() == 0 {
            0
        } else {
            self.buffer.line_count()
        }
    }

    /// Replace the whole text as one step that can be undone.
    pub fn rewrite(&mut self, new: Rewrite) {
        let old = std::mem::replace(&mut self.buffer, new.buffer);
        let before = self.cursor;
        self.set_cursor(Cursor::default());
        self.band = None;
        self.history.record(Edit {
            at: 0,
            removed: old.into_text(),
            inserted: new.text,
            before,
            after: self.cursor,
            state: TextState::new(),
        });
        self.scroll = Scroll::default();
    }

    pub fn state(&self) -> TextState {
        self.history.state()
    }

    pub fn knows(&self, state: TextState) -> bool {
        self.history.knows(state)
    }

    /// Undo can return to the text as it is now, even in the middle of a word.
    pub fn keep_state(&mut self) -> TextState {
        self.history.end_typing();
        self.state()
    }

    pub fn focus(&mut self) {
        self.wants_focus = true;
    }

    /// Select a part of the text, highlight its lines and show it.
    pub fn show_range(&mut self, range: Range<usize>, kind: Option<ChangeKind>) {
        // The text may have changed since the range was found.
        let text = self.buffer.text();
        let end = text.floor_char_boundary(range.end);
        let start = text.floor_char_boundary(range.start.min(end));
        let lines = self.buffer.line_of(start)..self.buffer.line_of(end) + 1;
        self.band = Some(Band { lines, kind });
        self.cursor = Cursor {
            anchor: end,
            head: start,
        };
        self.reveal = Some(Reveal::CaretWithContext);
    }

    /// What was asked for since the last call and goes beyond this text.
    pub fn take_beyond(&mut self) -> Option<Beyond> {
        self.beyond.take()
    }

    pub fn clear_band(&mut self) {
        self.band = None;
        self.cursor.anchor = self.cursor.head;
    }

    fn set_cursor(&mut self, cursor: Cursor) {
        self.cursor = cursor;
        self.wanted_x = None;
        self.reveal = Some(Reveal::Caret);
    }

    fn selected_text(&self) -> &str {
        &self.buffer.text()[self.cursor.range()]
    }

    fn replace(&mut self, range: Range<usize>, with: &str) {
        let before = self.cursor;
        let removed = self.buffer.replace(range.clone(), with);
        self.set_cursor(Cursor::at(range.start + with.len()));
        self.band = None;
        self.history.record(Edit {
            at: range.start,
            removed,
            inserted: with.to_string(),
            before,
            after: self.cursor,
            state: TextState::new(),
        });
    }

    fn insert(&mut self, text: &str) {
        self.replace(self.cursor.range(), text);
    }

    fn undo(&mut self) -> bool {
        let Some(edit) = self.history.undo() else {
            self.beyond = Some(Beyond::Undo);
            return false;
        };
        let end = edit.at + edit.inserted.len();
        self.buffer.replace(edit.at..end, &edit.removed);
        self.set_cursor(edit.before);
        self.band = None;
        self.history.undone(edit);
        true
    }

    fn redo(&mut self) -> bool {
        let Some(edit) = self.history.redo() else {
            self.beyond = Some(Beyond::Redo);
            return false;
        };
        let end = edit.at + edit.removed.len();
        self.buffer.replace(edit.at..end, &edit.inserted);
        self.set_cursor(edit.after);
        self.band = None;
        self.history.redone(edit);
        true
    }
}
