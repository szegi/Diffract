//! The list of what a search found.

use std::ops::Range;

use diffract_bigfile::{BigFile, Hit, Search};
use eframe::egui::text::LayoutJob;
use eframe::egui::{vec2, CursorIcon, Id, Rect, Sense, Stroke, TextFormat, Ui};

use crate::code::append_text;
use crate::format::count;
use crate::theme::{code_font, palette, Palette, SMALL_SIZE};
use crate::widgets::text::paint_line;
use crate::widgets::{Extent, Scroll};

const ROW: f32 = 22.0;
pub(super) const LIST_HEIGHT: f32 = ROW * 7.0;

/// Bytes shown before and after a hit, and of a long hit.
const BEFORE: u64 = 40;
const AFTER: u64 = 200;
const MOST_SHOWN: u32 = 200;

#[derive(Default)]
pub(super) struct HitList {
    scroll: Scroll,
    range: Range<usize>,
    lines: Vec<HitLine>,
    reveal: Option<usize>,
}

/// A hit with some of the text around it.
struct HitLine {
    number: u64,
    before: String,
    hit: String,
    after: String,
}

impl HitList {
    pub fn reveal(&mut self, index: usize) {
        self.reveal = Some(index);
    }

    /// Returns the index of a clicked hit.
    pub fn show(
        &mut self,
        ui: &Ui,
        id: Id,
        rect: Rect,
        (file, search): (&BigFile, &Search),
        current: Option<usize>,
    ) -> Option<usize> {
        let p = palette(ui);
        ui.painter().rect_filled(rect, 0.0, p.surface);
        let edge = Stroke::new(1.0, p.line);
        ui.painter().hline(rect.x_range(), rect.top() + 0.5, edge);
        let kept = search.kept();
        let content = Extent {
            width: 0.0,
            height: kept as f64 * f64::from(ROW),
        };
        if let Some(index) = self.reveal.take() {
            self.scroll.include_row(rect.height(), ROW, index);
        }
        let view = self.scroll.show(ui, id.with("scroll"), rect, content);
        let response = ui.interact(view, id, Sense::click());
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let range = self.scroll.rows(view, ROW, kept);
        if range != self.range {
            let hits = range.clone().filter_map(|index| search.hit(index));
            self.lines = hits.map(|hit| HitLine::read(file, hit)).collect();
            self.range = range;
        }

        let hovered = response
            .hover_pos()
            .map(|pointer| self.scroll.row_at(view, ROW, pointer.y, usize::MAX));
        let painter = ui.painter_at(view);
        for (index, line) in self.range.clone().zip(&self.lines) {
            let top = self.scroll.row_top(view, ROW, index);
            let row = Rect::from_x_y_ranges(view.x_range(), top..=top + ROW);
            if current == Some(index) {
                painter.rect_filled(row, 0.0, p.selected);
            } else if hovered == Some(index) {
                painter.rect_filled(row, 0.0, p.hover);
            }
            paint_line(&painter, row.shrink2(vec2(12.0, 0.0)), line.job(p));
        }
        hovered.filter(|index| response.clicked() && *index < kept)
    }
}

impl HitLine {
    fn read(file: &BigFile, hit: Hit) -> HitLine {
        let start = hit.offset.saturating_sub(BEFORE);
        let inside = (hit.offset - start) as usize;
        let length = hit.length.min(MOST_SHOWN);
        let end = hit.offset + u64::from(length) + AFTER;
        // The viewer itself reports when the file cannot be read.
        let bytes = file.excerpt(start..end).unwrap_or_default();
        let (before, rest) = bytes.split_at(inside.min(bytes.len()));
        let (found, after) = rest.split_at((length as usize).min(rest.len()));
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).replace('\u{fffd}', "");
        let before = text(before);
        let after = text(after);
        HitLine {
            number: hit.line + 1,
            before: before.rsplit('\n').next().unwrap_or("").trim_start().into(),
            hit: text(found),
            after: after.lines().next().unwrap_or("").into(),
        }
    }

    fn job(&self, p: &Palette) -> LayoutJob {
        let font = code_font(SMALL_SIZE);
        let quiet = TextFormat::simple(font.clone(), p.muted);
        let mut strong = TextFormat::simple(font.clone(), p.text);
        strong.background = p.mark(p.modified);
        let mut job = LayoutJob::default();
        let number = TextFormat::simple(font, p.faint);
        job.append(&count(self.number), 0.0, number);
        job.append(" ", 7.0, quiet.clone());
        append_text(&mut job, &self.before, &quiet);
        append_text(&mut job, &self.hit, &strong);
        append_text(&mut job, &self.after, &quiet);
        job
    }
}
