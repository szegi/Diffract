//! Drawing one line of a diff.

use std::ops::Range;

use diffract_core::decode::DecodeKind;
use diffract_core::render::{Line, Owner};
use diffract_core::ChangeKind;
use eframe::egui::{pos2, vec2, Align2, Color32, Painter, Rect, Ui};

use crate::code::{LineLook, SelectedPart, ShownLine};
use crate::model::Model;
use crate::theme::{code_font, palette, ui_font, Palette, CODE_SIZE};

pub const ROW: f32 = 20.0;
const TEXT_PAD: f32 = 10.0;
const SIGN_WIDTH: f32 = 18.0;

/// What is the same for all lines on screen.
pub struct LinePainter<'l> {
    pub palette: &'l Palette,
    needle: &'l str,
    selected: Option<usize>,
    /// A difference to point out, and how strongly.
    flash: Option<(usize, f32)>,
}

pub struct LineCell<'l> {
    pub line: Line<'l>,
    /// Line numbers, each right-aligned at an offset from the left.
    pub numbers: &'l [(f32, Option<usize>)],
    pub gutter: f32,
    pub sign: Option<char>,
    pub kind: Option<ChangeKind>,
    pub emphasis: Option<Range<usize>>,
    pub selected: Option<SelectedPart>,
}

impl<'l> LinePainter<'l> {
    pub fn new(ui: &Ui, model: &'l Model, flash: Option<(usize, f32)>) -> LinePainter<'l> {
        LinePainter {
            palette: palette(ui),
            needle: model.comparison.as_ref().map_or("", |c| &c.needle),
            selected: model.changes.selected(),
            flash,
        }
    }

    /// Draw a line into `rect`, its text scrolled sideways.
    pub fn paint(&self, painter: &Painter, rect: Rect, cell: &LineCell, scrolled: f64) {
        let p = self.palette;
        let owner = cell.line.owner.change();
        let is_selected = owner.is_some() && owner == self.selected;
        let color = cell.kind.map(|kind| p.kind(kind));
        if let Some(color) = color {
            painter.rect_filled(rect, 0.0, p.tint(color));
        }
        if is_selected {
            painter.rect_filled(rect, 0.0, p.selected);
        }
        if let (Some(color), Some((_, strength))) =
            (color, self.flash.filter(|flash| owner == Some(flash.0)))
        {
            painter.rect_filled(rect, 0.0, p.mark(color).gamma_multiply(strength));
        }

        let number_color = match color {
            _ if is_selected => p.text,
            Some(color) => color,
            None => p.faint,
        };
        for (right, number) in cell.numbers {
            if let Some(number) = number {
                painter.text(
                    pos2(rect.left() + right, rect.center().y),
                    Align2::RIGHT_CENTER,
                    number + 1,
                    code_font(CODE_SIZE - 1.0),
                    number_color,
                );
            }
        }
        let text_left = rect.left() + cell.text_offset();
        if let Some(sign) = cell.sign {
            let at = pos2(text_left - SIGN_WIDTH / 2.0, rect.center().y);
            let font = code_font(CODE_SIZE);
            let color = color.unwrap_or(p.faint);
            painter.text(at, Align2::CENTER_CENTER, sign, font, color);
        }
        let area = Rect::from_min_max(pos2(text_left, rect.top()), rect.max);
        let painter = painter.with_clip_rect(area.intersect(painter.clip_rect()));
        self.paint_text(&painter, area, cell, scrolled);
    }

    /// The position in the line's text that is closest to `x` on screen.
    pub fn byte_at(
        &self,
        painter: &Painter,
        rect: Rect,
        cell: &LineCell,
        scrolled: f64,
        x: f32,
    ) -> usize {
        let left = rect.left() + cell.text_offset();
        self.layout(painter, left, cell, scrolled).byte_at(x)
    }

    /// Lay out the text of a line whose text area starts at `left`.
    fn layout<'c>(
        &self,
        painter: &Painter,
        left: f32,
        cell: &LineCell<'c>,
        scrolled: f64,
    ) -> ShownLine<'c> {
        let p = self.palette;
        let mark = cell
            .kind
            .map_or(Color32::TRANSPARENT, |k| p.mark(p.kind(k)));
        let look = LineLook {
            palette: p,
            font: code_font(CODE_SIZE),
            emphasis: cell.emphasis.clone().map(|range| (range, mark)),
            needle: self.needle,
            opacity: if cell.is_ignored() { 0.45 } else { 1.0 },
        };
        ShownLine {
            text: cell.line.text,
            galley: painter.layout_job(look.job(cell.line.text)),
            left: (f64::from(left + TEXT_PAD) - scrolled) as f32,
        }
    }

    fn paint_text(&self, painter: &Painter, area: Rect, cell: &LineCell, scrolled: f64) {
        let p = self.palette;
        let shown = self.layout(painter, area.left(), cell, scrolled);
        if let Some(part) = &cell.selected {
            let shape = Rect::from_x_y_ranges(shown.span(part), area.y_range());
            painter.rect_filled(shape, 0.0, p.text_selection);
        }
        let ShownLine { galley, left, .. } = shown;
        let mut end = left + galley.size().x;
        let at = pos2(left, area.center().y - galley.size().y / 2.0);
        painter.galley(at, galley, p.text);
        if cell.is_ignored() {
            let at = pos2(end + 12.0, area.center().y);
            let note = painter.text(at, Align2::LEFT_CENTER, "ignored", ui_font(10.5), p.faint);
            end = note.right();
        }
        if let Some(kind) = cell.line.decoded {
            let at = pos2(end + 18.0, area.center().y);
            let label = decoded_label(kind);
            let font = ui_font(10.5);
            let galley = painter.layout_no_wrap(label.to_string(), font, p.accent);
            let size = galley.size() + vec2(12.0, 2.0);
            let badge = Rect::from_min_size(at - vec2(6.0, size.y / 2.0), size);
            painter.rect_filled(badge, 7, p.selected);
            painter.galley(badge.min + vec2(6.0, 1.0), galley, p.accent);
        }
    }

    pub fn paint_gap(&self, painter: &Painter, rect: Rect, gutter: f32) {
        let area = Rect::from_min_max(pos2(rect.left() + gutter, rect.top()), rect.max);
        painter.rect_filled(area, 0.0, self.palette.gap);
    }
}

impl LineCell<'_> {
    fn text_offset(&self) -> f32 {
        self.gutter + self.sign.map_or(0.0, |_| SIGN_WIDTH)
    }

    /// Where what matters begins, from the left edge of the text: the part
    /// that differs, or else the first character.
    pub fn place(&self, char_width: f32) -> f64 {
        let text = self.line.text;
        let indent = text.len() - text.trim_start().len();
        let start = self.emphasis.as_ref().map_or(indent, |part| part.start);
        let before = text.get(..start).map_or(0, |text| text.chars().count());
        before as f64 * f64::from(char_width)
    }

    fn is_ignored(&self) -> bool {
        self.line.owner == Owner::Ignored
    }
}

fn decoded_label(kind: DecodeKind) -> &'static str {
    match kind.code() {
        1 => "JSON in string",
        2 => "JWT",
        3 => "base64 text",
        _ => "base64 JSON",
    }
}

/// The part of `a` that differs from `b`: what is left without the common
/// beginning and end.
pub fn differing_part(a: &str, b: &str) -> Option<Range<usize>> {
    // The comma after a value is not part of the difference.
    let a = a.strip_suffix(',').unwrap_or(a);
    let b = b.strip_suffix(',').unwrap_or(b);
    let same = |(x, y): &(char, char)| x == y;
    let length = |(c, _): (char, char)| c.len_utf8();
    let start: usize = a.chars().zip(b.chars()).take_while(same).map(length).sum();
    let (rest_a, rest_b) = (&a[start..], &b[start..]);
    let ends = rest_a.chars().rev().zip(rest_b.chars().rev());
    let end = a.len() - ends.take_while(same).map(length).sum::<usize>();
    (start < end).then_some(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_differs_within_a_line() {
        let part = |a, b| differing_part(a, b).map(|range| &a[range]);
        assert_eq!(part(r#""n": 12,"#, r#""n": 152"#), None);
        assert_eq!(part(r#""n": 152"#, r#""n": 12,"#), Some("5"));
        assert_eq!(part("łąka", "łęka"), Some("ą"));
        assert_eq!(part("aaa", "aa"), Some("a"));
        assert_eq!(part("same", "same"), None);
    }
}
