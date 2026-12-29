//! Selecting text that is shown line by line and cannot be edited.

use std::ops::Range;

use eframe::egui::{PointerButton, Pos2, Response, Ui};
use unicode_segmentation::UnicodeSegmentation;

/// A place in the text: a line, and a byte offset in it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextPos {
    pub line: usize,
    pub byte: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: TextPos,
    pub head: TextPos,
}

/// The selected part of one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedPart {
    pub bytes: Range<usize>,
    /// The selection goes on in the next line.
    pub has_break: bool,
}

impl Selection {
    fn at(pos: TextPos) -> Selection {
        Selection {
            anchor: pos,
            head: pos,
        }
    }

    /// Everything in lines `0..count`.
    pub fn all(count: usize) -> Selection {
        Selection {
            anchor: TextPos::default(),
            head: TextPos {
                line: count,
                byte: 0,
            },
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn start(&self) -> TextPos {
        self.anchor.min(self.head)
    }

    pub fn end(&self) -> TextPos {
        self.anchor.max(self.head)
    }

    /// The lines it touches, of `count`.
    pub fn lines(&self, count: usize) -> Range<usize> {
        self.start().line.min(count)..(self.end().line + 1).min(count)
    }

    /// What is selected of a line that is `length` bytes long.
    pub fn part_of(&self, line: usize, length: usize) -> Option<SelectedPart> {
        let (start, end) = (self.start(), self.end());
        if self.is_empty() || line < start.line || line > end.line {
            return None;
        }
        let from = if line == start.line { start.byte } else { 0 };
        let has_break = line < end.line;
        let to = if has_break { length } else { end.byte };
        Some(SelectedPart {
            bytes: from.min(length)..to.min(length),
            has_break,
        })
    }

    /// Change the selection with the mouse: press, drag, Shift, and a double
    /// click for a word. `find` tells what is at a point on screen; the line
    /// it returns is only used for finding words.
    pub fn follow_pointer<L: AsRef<str>>(
        &mut self,
        ui: &Ui,
        response: &Response,
        find: impl FnOnce(Pos2) -> (TextPos, L),
    ) {
        let (is_pressed, shift, is_double) = ui.input(|i| {
            let pointer = &i.pointer;
            (
                pointer.primary_pressed(),
                i.modifiers.shift,
                pointer.button_double_clicked(PointerButton::Primary),
            )
        });
        // A tap can begin and end between two frames.
        let starts = is_pressed && (response.is_pointer_button_down_on() || response.clicked());
        let is_word = is_double && response.double_clicked();
        if !starts && !is_word && !response.dragged_by(PointerButton::Primary) {
            return;
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };
        response.request_focus();
        let (pos, line) = find(pointer);
        if is_word {
            let word = word_at(line.as_ref(), pos.byte);
            let at = |byte| TextPos { byte, ..pos };
            self.anchor = at(word.start);
            self.head = at(word.end);
        } else if starts && !shift {
            *self = Selection::at(pos);
        } else {
            self.head = pos;
        }
    }
}

/// The word around a position, or the space or sign there.
pub fn word_at(line: &str, at: usize) -> Range<usize> {
    let mut words = line.split_word_bound_indices();
    let word = words.find(|(start, word)| at < start + word.len());
    word.map_or(line.len()..line.len(), |(start, word)| {
        start..start + word.len()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(line: usize, byte: usize) -> TextPos {
        TextPos { line, byte }
    }

    #[test]
    fn knows_the_selected_part_of_each_line() {
        // Dragged upwards, from line 3 to line 1.
        let selection = Selection {
            anchor: pos(3, 2),
            head: pos(1, 4),
        };
        let part = |line| {
            let part = selection.part_of(line, 10)?;
            Some((part.bytes, part.has_break))
        };
        assert_eq!(part(0), None);
        assert_eq!(part(1), Some((4..10, true)));
        assert_eq!(part(2), Some((0..10, true)));
        assert_eq!(part(3), Some((0..2, false)));
        assert_eq!(part(4), None);
        assert_eq!(selection.lines(3), 1..3);
        assert_eq!(Selection::at(pos(1, 1)).part_of(1, 10), None);
    }

    #[test]
    fn finds_words() {
        let line = r#""name": "Zoë Ann""#;
        assert_eq!(&line[word_at(line, 2)], "name");
        assert_eq!(&line[word_at(line, 10)], "Zoë");
        assert_eq!(word_at(line, line.len()), line.len()..line.len());
    }
}
