use std::sync::Arc;

use eframe::egui::{Galley, Painter, Rangef};

use super::bidi::{index_in_galley, x_in_galley, Places};
use super::{count_chars, nth_char, LineLook, SelectedPart, MAX_CHARS};

/// How a selected line break is shown.
const BREAK_WIDTH: f32 = 4.0;

/// A line laid out by [`LineLook`], at its place on screen.
pub struct ShownLine<'t> {
    pub text: &'t str,
    pub galley: Arc<Galley>,
    pub left: f32,
    /// For lines with text from right to left.
    places: Option<Places>,
}

impl<'t> ShownLine<'t> {
    pub fn new(painter: &Painter, look: &LineLook, text: &'t str, left: f32) -> ShownLine<'t> {
        let (job, segments) = look.job_in_order(text);
        ShownLine {
            text,
            places: Places::find(painter, &job, segments),
            galley: painter.layout_job(job),
            left,
        }
    }

    /// The position in the text that is closest to `x`.
    pub fn byte_at(&self, x: f32) -> usize {
        let x = x - self.left;
        if let Some(places) = &self.places {
            return places.byte_at(self.text, x);
        }
        let index = index_in_galley(&self.galley, x);
        // Past this, only the number of further characters is shown.
        if index >= MAX_CHARS {
            return self.text.len();
        }
        nth_char(self.text, index)
    }

    fn x_of(&self, byte: usize) -> f32 {
        let index = count_chars(&self.text[..byte]).min(MAX_CHARS);
        self.left + x_in_galley(&self.galley, index)
    }

    /// Where a part of the line is. With text from right to left it can be in
    /// several places.
    pub fn spans(&self, part: &SelectedPart) -> Vec<Rangef> {
        let mut spans = match &self.places {
            Some(places) => {
                let spans = places.spans(self.text, &part.bytes).into_iter();
                let moved = |x: Rangef| Rangef::new(self.left + x.min, self.left + x.max);
                spans.map(moved).collect()
            }
            None => vec![Rangef::new(
                self.x_of(part.bytes.start),
                self.x_of(part.bytes.end),
            )],
        };
        if part.has_break {
            let end = self.left + self.galley.size().x;
            match spans.last_mut() {
                Some(last) => last.max += BREAK_WIDTH,
                None => spans.push(Rangef::new(end, end + BREAK_WIDTH)),
            }
        }
        spans
    }
}
