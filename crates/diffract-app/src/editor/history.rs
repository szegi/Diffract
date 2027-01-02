//! Undo and redo.

use super::{Cursor, TextState};

/// Edits that are kept, and the text they may hold in all.
const MAX_EDITS: usize = 1000;
const MAX_BYTES: usize = 256 << 20;

pub struct Edit {
    pub at: usize,
    pub removed: String,
    pub inserted: String,
    pub before: Cursor,
    pub after: Cursor,
    /// The text with this edit.
    pub state: TextState,
}

pub struct History {
    /// The text before all edits that are kept.
    oldest: TextState,
    done: Vec<Edit>,
    undone: Vec<Edit>,
    /// The next typed character may join the latest edit.
    is_typing: bool,
}

impl Default for History {
    fn default() -> History {
        History {
            oldest: TextState::new(),
            done: Vec::new(),
            undone: Vec::new(),
            is_typing: false,
        }
    }
}

impl History {
    pub fn state(&self) -> TextState {
        self.done.last().map_or(self.oldest, |edit| edit.state)
    }

    /// The text is in this state, or undo or redo can lead to it.
    pub fn knows(&self, state: TextState) -> bool {
        let mut edits = self.done.iter().chain(&self.undone);
        self.oldest == state || edits.any(|edit| edit.state == state)
    }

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
                last.state = edit.state;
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
        if let Some(last) = self.done.drain(..self.done.len() - kept).next_back() {
            self.oldest = last.state;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_of_forgotten_edits_are_unknown() {
        let mut history = History::default();
        let first = history.state();
        let mut states = Vec::new();
        for at in 0..MAX_EDITS + 2 {
            let state = TextState::new();
            states.push(state);
            history.record(Edit {
                at,
                removed: String::new(),
                inserted: "ab".into(),
                before: Cursor::at(at),
                after: Cursor::at(at),
                state,
            });
        }
        assert!(!history.knows(first) && !history.knows(states[0]));
        assert!(history.knows(states[1]));
        while history.undo().is_some() {}
        assert_eq!(history.state(), states[1], "the text before the edits kept");
    }
}
