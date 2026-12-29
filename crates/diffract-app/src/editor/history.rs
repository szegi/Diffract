//! Undo and redo.

use super::Cursor;

/// Edits that are kept, and the text they may hold in all.
const MAX_EDITS: usize = 1000;
const MAX_BYTES: usize = 256 << 20;

pub struct Edit {
    pub at: usize,
    pub removed: String,
    pub inserted: String,
    pub before: Cursor,
    pub after: Cursor,
}

#[derive(Default)]
pub struct History {
    done: Vec<Edit>,
    undone: Vec<Edit>,
    /// The next typed character may join the latest edit.
    is_typing: bool,
}

impl History {
    pub fn record(&mut self, edit: Edit) {
        self.undone.clear();
        let is_typed = edit.removed.is_empty() && edit.inserted.chars().count() == 1;
        let starts_word = edit.inserted.starts_with(char::is_whitespace);
        match self.done.last_mut() {
            Some(last)
                if self.is_typing
                    && is_typed
                    && !starts_word
                    && last.at + last.inserted.len() == edit.at =>
            {
                last.inserted.push_str(&edit.inserted);
                last.after = edit.after;
            }
            _ => self.done.push(edit),
        }
        self.is_typing = is_typed;
        self.forget_old();
    }

    /// Later typing starts a new step.
    pub fn end_typing(&mut self) {
        self.is_typing = false;
    }

    /// The edit to take back. Pass it to [`History::undone`] afterwards.
    pub fn undo(&mut self) -> Option<Edit> {
        self.end_typing();
        self.done.pop()
    }

    pub fn undone(&mut self, edit: Edit) {
        self.undone.push(edit);
    }

    pub fn redo(&mut self) -> Option<Edit> {
        self.end_typing();
        self.undone.pop()
    }

    pub fn redone(&mut self, edit: Edit) {
        self.done.push(edit);
    }

    fn forget_old(&mut self) {
        let mut bytes = 0;
        let mut kept = 0;
        for edit in self.done.iter().rev().take(MAX_EDITS) {
            bytes += edit.removed.len() + edit.inserted.len();
            if bytes > MAX_BYTES && kept > 0 {
                break;
            }
            kept += 1;
        }
        self.done.drain(..self.done.len() - kept);
    }
}
