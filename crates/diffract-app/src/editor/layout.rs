//! Finding positions in lines. Short lines are laid out as a whole. Of very
//! long ones (minified documents) only the visible part is, assuming that
//! every character is as wide as a digit.

use std::ops::Range;
use std::sync::Arc;

use eframe::egui::{Galley, Painter, Rangef};

use crate::code::{count_chars, index_in_galley, nth_char, plain_line, x_in_galley, Places};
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
    /// For text from right to left.
    places: Option<Places>,
}

impl LinePart {
    /// Where a position is, or the closest end of this part.
    pub(super) fn x_of(&self, line: &str, at: usize) -> f64 {
        let text = &line[self.bytes.clone()];
        let at = at.clamp(self.bytes.start, self.bytes.end) - self.bytes.start;
        let x = match &self.places {
            Some(places) => places.x_of(text, at),
            None => x_in_galley(&self.galley, count_chars(&text[..at])),
        };
        self.x + f64::from(x)
    }

    pub(super) fn byte_at(&self, line: &str, x: f64) -> usize {
        let text = &line[self.bytes.clone()];
        let x = (x - self.x) as f32;
        let at = match &self.places {
            Some(places) => places.byte_at(text, x),
            None => nth_char(text, index_in_galley(&self.galley, x)),
        };
        self.bytes.start + at
    }

    /// Where a range of the line is, as far as it is in this part.
    pub(super) fn spans(&self, line: &str, range: Range<usize>) -> Vec<(f64, f64)> {
        let Some(places) = &self.places else {
            return vec![(self.x_of(line, range.start), self.x_of(line, range.end))];
        };
        let inside = |at: usize| at.clamp(self.bytes.start, self.bytes.end) - self.bytes.start;
        let part = inside(range.start)..inside(range.end);
        let spans = places.spans(&line[self.bytes.clone()], &part).into_iter();
        let moved = |x: Rangef| (self.x + f64::from(x.min), self.x + f64::from(x.max));
        spans.map(moved).collect()
    }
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
        let text = &line[bytes.clone()];
        let (job, segments) = plain_line(text, self.palette, code_font(CODE_SIZE));
        LinePart {
            places: Places::find(self.painter, &job, segments),
            galley: self.painter.layout_job(job),
            bytes,
            x,
        }
    }

    pub(super) fn x_of(&self, line: &str, at: usize) -> f64 {
        if line.len() > LONG {
            return count_chars(&line[..at]) as f64 * f64::from(self.char_width);
        }
        self.part(line, Rangef::EVERYTHING, 0.0).x_of(line, at)
    }

    pub(super) fn byte_at(&self, line: &str, x: f64) -> usize {
        if line.len() > LONG {
            let column = (x / f64::from(self.char_width)).round().max(0.0);
            return nth_char(line, column as usize);
        }
        self.part(line, Rangef::EVERYTHING, 0.0).byte_at(line, x)
    }
}
