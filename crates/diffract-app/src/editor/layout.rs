//! Finding positions in lines. Short lines are laid out as a whole. Of very
//! long ones (minified documents) only the visible part is, assuming that
//! every character is as wide as a digit.

use std::ops::Range;
use std::sync::Arc;

use eframe::egui::text::{CCursor, CharIndex};
use eframe::egui::{Galley, Painter, Rangef, Vec2};

use crate::code::{count_chars, nth_char, plain_job};
use crate::theme::{code_font, Palette, CODE_SIZE};

/// Lines with more bytes than this are laid out in part.
const LONG: usize = 4096;

pub(super) struct Metrics<'p> {
    pub painter: &'p Painter,
    pub palette: &'p Palette,
    pub char_width: f32,
}

/// The part of a line that is laid out.
pub(super) struct LinePart {
    pub galley: Arc<Galley>,
    /// Where it is in the line.
    pub bytes: Range<usize>,
    pub x: f64,
}

impl<'p> Metrics<'p> {
    pub(super) fn new(painter: &'p Painter, palette: &'p Palette) -> Metrics<'p> {
        let char_width = painter.fonts_mut(|f| f.glyph_width(&code_font(CODE_SIZE), '0'));
        Metrics {
            painter,
            palette,
            char_width,
        }
    }

    /// Lay out what of `line` lies in a horizontal range.
    pub(super) fn part(&self, line: &str, visible: Rangef, scrolled: f64) -> LinePart {
        let mut bytes = 0..line.len();
        let mut x = 0.0;
        if line.len() > LONG {
            let char_width = f64::from(self.char_width);
            let first = (scrolled / char_width) as usize;
            let first = first.saturating_sub(8);
            let count = (visible.span() / self.char_width) as usize + 24;
            bytes.start = nth_char(line, first);
            bytes.end = bytes.start + nth_char(&line[bytes.start..], count);
            x = first as f64 * char_width;
        }
        let job = plain_job(&line[bytes.clone()], self.palette, code_font(CODE_SIZE));
        LinePart {
            galley: self.painter.layout_job(job),
            bytes,
            x,
        }
    }

    pub(super) fn x_of(&self, line: &str, at: usize) -> f64 {
        if line.len() > LONG {
            return count_chars(&line[..at]) as f64 * f64::from(self.char_width);
        }
        let part = self.part(line, Rangef::EVERYTHING, 0.0);
        let index = CharIndex(count_chars(&line[..at]));
        f64::from(part.galley.pos_from_cursor(CCursor::new(index)).left())
    }

    pub(super) fn byte_at(&self, line: &str, x: f64) -> usize {
        if line.len() > LONG {
            let column = (x / f64::from(self.char_width)).round().max(0.0);
            return nth_char(line, column as usize);
        }
        let part = self.part(line, Rangef::EVERYTHING, 0.0);
        let cursor = part.galley.cursor_from_pos(Vec2::new(x as f32, 0.0));
        nth_char(line, cursor.index.0)
    }
}
