use std::sync::Arc;

use eframe::egui::text::{CCursor, CharIndex};
use eframe::egui::{vec2, Galley, Rangef};

use super::{count_chars, nth_char, SelectedPart, MAX_CHARS};

/// How a selected line break is shown.
const BREAK_WIDTH: f32 = 4.0;

/// A line laid out by [`super::LineLook`], at its place on screen.
pub struct ShownLine<'t> {
    pub text: &'t str,
    pub galley: Arc<Galley>,
    pub left: f32,
}

impl ShownLine<'_> {
    /// The position in the text that is closest to `x`.
    pub fn byte_at(&self, x: f32) -> usize {
        let inside = vec2(x - self.left, 0.0);
        let index = self.galley.cursor_from_pos(inside).index.0;
        // Past this, only the number of further characters is shown.
        if index >= MAX_CHARS {
            return self.text.len();
        }
        nth_char(self.text, index)
    }

    pub fn x_of(&self, byte: usize) -> f32 {
        let index = CharIndex(count_chars(&self.text[..byte]).min(MAX_CHARS));
        self.left + self.galley.pos_from_cursor(CCursor::new(index)).left()
    }

    pub fn span(&self, part: &SelectedPart) -> Rangef {
        let break_width = if part.has_break { BREAK_WIDTH } else { 0.0 };
        let end = self.x_of(part.bytes.end) + break_width;
        Rangef::new(self.x_of(part.bytes.start), end)
    }
}
