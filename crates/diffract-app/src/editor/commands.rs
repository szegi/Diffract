//! Moving the caret and deleting.

use unicode_segmentation::UnicodeSegmentation;

use super::{Cursor, Editor};
use crate::code::word_at;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
}

impl Editor {
    pub(super) fn go(&mut self, motion: Motion, selecting: bool) {
        self.history.end_typing();
        let selected = self.cursor.range();
        let head = match motion {
            // Without Shift, a selection collapses to the side moved to.
            Motion::Left if !selecting && !selected.is_empty() => selected.start,
            Motion::Right if !selecting && !selected.is_empty() => selected.end,
            _ => self.target(motion),
        };
        self.move_head(head, selecting);
    }

    pub(super) fn move_head(&mut self, head: usize, selecting: bool) {
        let anchor = if selecting { self.cursor.anchor } else { head };
        self.set_cursor(Cursor { anchor, head });
    }

    /// Delete the selection, or the text up to where the motion leads.
    pub(super) fn delete(&mut self, motion: Motion) -> bool {
        let range = if self.cursor.is_empty() {
            let (head, target) = (self.cursor.head, self.target(motion));
            head.min(target)..head.max(target)
        } else {
            self.cursor.range()
        };
        if range.is_empty() {
            return false;
        }
        self.replace(range, "");
        true
    }

    pub(super) fn select_all(&mut self) {
        self.cursor = Cursor {
            anchor: 0,
            head: self.buffer.len(),
        };
    }

    pub(super) fn select_word(&mut self, at: usize) {
        let line = self.buffer.line_range(self.buffer.line_of(at));
        let text = &self.buffer.text()[line.clone()];
        let word = word_at(text, at - line.start);
        self.cursor = Cursor {
            anchor: line.start + word.start,
            head: line.start + word.end,
        };
    }

    pub(super) fn select_line(&mut self, at: usize) {
        let line = self.buffer.line_range(self.buffer.line_of(at));
        self.cursor = Cursor {
            anchor: line.start,
            head: (line.end + 1).min(self.buffer.len()),
        };
    }

    fn target(&self, motion: Motion) -> usize {
        let head = self.cursor.head;
        let line = self.buffer.line_range(self.buffer.line_of(head));
        let text = self.buffer.text();
        let (before, after) = (&text[line.start..head], &text[head..line.end]);
        match motion {
            Motion::Left => match last_grapheme(before) {
                Some(grapheme) => head - grapheme.len(),
                None => head.saturating_sub(1),
            },
            Motion::Right => match after.graphemes(true).next() {
                Some(grapheme) => head + grapheme.len(),
                None => (head + 1).min(text.len()),
            },
            Motion::WordLeft => {
                let mut words = before.split_word_bound_indices().rev();
                match words.find(|(_, word)| !word.trim().is_empty()) {
                    Some((start, _)) => line.start + start,
                    None if before.is_empty() => head.saturating_sub(1),
                    None => line.start,
                }
            }
            Motion::WordRight => {
                let mut words = after.split_word_bound_indices().skip(1);
                match words.find(|(_, word)| !word.trim().is_empty()) {
                    Some((start, _)) => head + start,
                    None if after.is_empty() => (head + 1).min(text.len()),
                    None => line.end,
                }
            }
            Motion::LineStart => {
                // First to the text, then to the margin.
                let content = &text[line.clone()];
                let indent = content.len() - content.trim_start().len();
                let first = line.start + indent;
                if head == first {
                    line.start
                } else {
                    first
                }
            }
            Motion::LineEnd => line.end,
            Motion::DocumentStart => 0,
            Motion::DocumentEnd => text.len(),
        }
    }
}

fn last_grapheme(text: &str) -> Option<&str> {
    text.graphemes(true).next_back()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(text: &str, at: usize) -> Editor {
        let mut editor = Editor::default();
        editor.set_text(text.into());
        editor.cursor = Cursor::at(at);
        editor
    }

    #[test]
    fn the_caret_moves_by_what_people_see() {
        // A letter with a combining accent is one step.
        let mut e = editor("ao\u{301}b\nc", 0);
        let mut stops = Vec::new();
        for _ in 0..6 {
            e.go(Motion::Right, false);
            stops.push(e.cursor.head);
        }
        assert_eq!(stops, [1, 4, 5, 6, 7, 7]);
        e.go(Motion::Left, false);
        e.go(Motion::Left, false);
        e.go(Motion::Left, false);
        assert_eq!(e.cursor.head, 4);
    }

    #[test]
    fn words_and_line_ends() {
        let mut e = editor("  \"first name\": 12\nnext", 0);
        e.go(Motion::LineEnd, false);
        assert_eq!(e.cursor.head, 18);
        e.go(Motion::WordLeft, true);
        assert_eq!(e.selected_text(), "12");
        e.go(Motion::LineStart, false);
        assert_eq!(e.cursor.head, 2);
        e.go(Motion::LineStart, false);
        assert_eq!(e.cursor.head, 0);
        e.select_word(4);
        assert_eq!(e.selected_text(), "first");
        e.select_line(4);
        assert_eq!(e.selected_text(), "  \"first name\": 12\n");
    }

    #[test]
    fn undo_takes_back_words_and_redo_repeats_them() {
        let mut e = editor("", 0);
        for c in ["a", "b", " ", "c", "d"] {
            e.insert(c);
        }
        assert!(e.undo());
        assert_eq!(e.text(), "ab");
        assert!(e.redo());
        assert_eq!(e.text(), "ab cd");
        assert!(e.delete(Motion::WordLeft));
        assert_eq!(e.text(), "ab ");
        e.rewrite(crate::editor::Rewrite::new("{}".into()));
        e.undo();
        e.undo();
        assert_eq!((e.text(), e.cursor), ("ab cd", Cursor::at(5)));
        // A new edit drops what was undone.
        e.insert("!");
        assert!(!e.redo());
    }
}
