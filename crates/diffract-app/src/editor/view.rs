//! Drawing the editor and handling the mouse.

use std::collections::HashMap;

use diffract_core::ChangeKind;
use eframe::egui::output::IMEOutput;
use eframe::egui::{
    pos2, vec2, Align2, CursorIcon, EventFilter, Id, Rangef, Rect, Response, Role, Sense, Stroke,
    Ui, WidgetInfo,
};

use super::input::Page;
use super::layout::Metrics;
use super::{Editor, Reveal, ROW};
use crate::theme::{code_font, palette, ui_font, Palette, CODE_SIZE, UI_SIZE};
use crate::widgets::Extent;

const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 8.0;

/// Screen readers get documents up to this size.
const MAX_READABLE: usize = 200_000;

const BLINK: f64 = 0.53;

const KEYS: EventFilter = EventFilter {
    tab: true,
    horizontal_arrows: true,
    vertical_arrows: true,
    escape: false,
};

pub struct EditorLook<'l> {
    pub id: Id,
    pub label: &'l str,
    /// Line numbers (from 1) to colour.
    pub marks: &'l HashMap<usize, ChangeKind>,
    /// The line (from 1) with a syntax error.
    pub error_line: Option<usize>,
    /// What Tab inserts.
    pub indent: &'l str,
    pub placeholder: &'l str,
}

impl Editor {
    /// Draw the editor into `rect`. The response says whether the text
    /// changed.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, look: &EditorLook) -> Response {
        let p = palette(ui);
        ui.painter().rect_filled(rect, 0.0, p.bg);
        let painter = ui.painter_at(rect);
        let metrics = Metrics::new(&painter, p);
        let digits = self.buffer.line_count().to_string().len() as f32;
        let gutter_width = (digits * metrics.char_width + 26.0).max(48.0);
        let (gutter, body) = rect.split_left_right_at_x(rect.left() + gutter_width);

        let content = Extent {
            width: self.buffer.widest_line() as f64 * f64::from(metrics.char_width)
                + f64::from(PAD_X * 2.0),
            height: self.buffer.line_count() as f64 * f64::from(ROW) + f64::from(PAD_Y * 2.0),
        };
        let view = self.scroll.show(ui, look.id.with("scroll"), body, content);
        let mut response = ui.interact(view, look.id, Sense::click_and_drag());
        response = response.on_hover_cursor(CursorIcon::Text);
        if std::mem::take(&mut self.wants_focus) {
            response.request_focus();
        }
        self.handle_pointer(ui, &response, view, &metrics);
        if response.has_focus() {
            ui.memory_mut(|m| m.set_focus_lock_filter(look.id, KEYS));
            let page = Page {
                height: view.height(),
                indent: look.indent,
                filter: KEYS,
            };
            if self.handle_events(ui, &metrics, &page) {
                response.mark_changed();
            }
        }
        if let Some(reveal) = self.reveal.take() {
            self.scroll_to_caret(reveal, view, &metrics);
            self.scroll.clamp(view, content);
        }

        self.paint_gutter(ui, gutter, view, look);
        self.paint_text(ui, view, &metrics, response.has_focus());
        if self.buffer.len() == 0 && self.composing.is_empty() {
            let at = view.min + vec2(PAD_X, PAD_Y + ROW / 2.0);
            let font = ui_font(UI_SIZE);
            painter.text(at, Align2::LEFT_CENTER, look.placeholder, font, p.faint);
        }
        self.describe(&response, look);
        response
    }

    fn describe(&self, response: &Response, look: &EditorLook) {
        response.widget_info(|| {
            let text = self.text();
            let text = if text.len() > MAX_READABLE { "" } else { text };
            let mut info = WidgetInfo::text_edit(true, text, text, look.placeholder);
            info.role = Role::TextInput;
            info.label = Some(look.label.to_string());
            info
        });
    }

    fn top_of(&self, view: Rect, line: usize) -> f32 {
        self.scroll.row_top(view, ROW, line) + PAD_Y
    }

    fn visible_lines(&self, view: Rect) -> std::ops::Range<usize> {
        let mut lines = self.scroll.rows(view, ROW, self.buffer.line_count());
        lines.start = lines.start.saturating_sub(1);
        lines
    }

    fn handle_pointer(&mut self, ui: &Ui, response: &Response, view: Rect, metrics: &Metrics) {
        let (clicks, shift) = ui.input(|i| (click_count(i), i.modifiers.shift));
        // Double clicks are known when the button is released.
        let is_repeated = clicks > 1 && response.clicked();
        let pressed = ui.input(|i| i.pointer.primary_pressed());
        // A tap can begin and end between two frames.
        let is_tap = pressed && response.clicked();
        if !response.is_pointer_button_down_on() && !is_repeated && !is_tap {
            return;
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };
        if !pressed && !response.dragged() && !is_repeated {
            return;
        }
        response.request_focus();
        self.history.end_typing();
        let y = f64::from(pointer.y - view.top() - PAD_Y) + self.scroll.y;
        let line = (y / f64::from(ROW)).max(0.0) as usize;
        let line = line.min(self.buffer.line_count() - 1);
        let x = f64::from(pointer.x - view.left() - PAD_X) + self.scroll.x;
        let start = self.buffer.line_range(line).start;
        let text = self.buffer.line(line);
        let part = metrics.part(text, view.x_range(), self.scroll.x);
        let at = start + part.byte_at(text, x);
        match clicks {
            2 => self.select_word(at),
            3 => self.select_line(at),
            _ if pressed => self.move_head(at, shift),
            _ if at != self.cursor.head => self.move_head(at, true),
            _ => {}
        }
        if !view.contains(pointer) {
            // Keep scrolling while the pointer is held outside.
            ui.ctx().request_repaint();
        }
    }

    fn scroll_to_caret(&mut self, reveal: Reveal, view: Rect, metrics: &Metrics) {
        let line = self.buffer.line_of(self.cursor.head);
        let row = f64::from(ROW);
        let top = line as f64 * row;
        let height = f64::from(view.height());
        self.scroll.y = match reveal {
            Reveal::Caret => {
                let lowest = top + row + f64::from(PAD_Y * 2.0) - height;
                self.scroll.y.max(lowest).min(top)
            }
            Reveal::CaretWithContext => top + f64::from(PAD_Y) - height / 3.0,
        };
        let start = self.buffer.line_range(line).start;
        let x = metrics.x_of(self.buffer.line(line), self.cursor.head - start);
        let width = f64::from(view.width());
        let right = self.scroll.x + width - f64::from(PAD_X * 4.0);
        if x < self.scroll.x || x > right {
            self.scroll.x = (x - width / 3.0).max(0.0);
        }
    }

    fn paint_gutter(&self, ui: &Ui, gutter: Rect, view: Rect, look: &EditorLook) {
        let p = palette(ui);
        let painter = ui.painter_at(gutter);
        let edge = Stroke::new(1.0, p.line_soft);
        painter.vline(gutter.right() - 0.5, gutter.y_range(), edge);
        for line in self.visible_lines(view) {
            let number = line + 1;
            let color = if look.error_line == Some(number) {
                p.rem
            } else {
                look.marks
                    .get(&number)
                    .map_or(p.faint, |kind| p.kind(*kind))
            };
            let middle = self.top_of(view, line) + ROW / 2.0;
            painter.text(
                pos2(gutter.right() - 10.0, middle),
                Align2::RIGHT_CENTER,
                number,
                code_font(CODE_SIZE),
                color,
            );
        }
    }

    fn paint_text(&self, ui: &Ui, view: Rect, metrics: &Metrics, has_focus: bool) {
        let p = metrics.palette;
        let painter = ui.painter_at(view);
        let selected = self.cursor.range();
        let left = f64::from(view.left() + PAD_X) - self.scroll.x;
        for line in self.visible_lines(view) {
            let top = self.top_of(view, line);
            let row = Rect::from_x_y_ranges(view.x_range(), top..=top + ROW);
            self.paint_band(&painter, p, row, line);
            let range = self.buffer.line_range(line);
            let text = self.buffer.line(line);
            let part = metrics.part(text, view.x_range(), self.scroll.x);
            if !selected.is_empty() && selected.start <= range.end && selected.end >= range.start {
                let inside = |at: usize| at.clamp(range.start, range.end) - range.start;
                let bytes = inside(selected.start)..inside(selected.end);
                let mut spans = part.spans(text, bytes);
                if selected.end > range.end {
                    let end = part.x + f64::from(part.galley.size().x);
                    let line_break = f64::from(metrics.char_width / 2.0);
                    spans.push((end, end + line_break));
                }
                for (from, to) in spans {
                    let span = Rangef::new((left + from) as f32, (left + to) as f32);
                    let shape = Rect::from_x_y_ranges(span, row.y_range());
                    painter.rect_filled(shape, 0.0, p.text_selection);
                }
            }
            let y = top + (ROW - part.galley.size().y) / 2.0;
            let at = pos2((left + part.x) as f32, y);
            painter.galley(at, part.galley, p.text);
        }
        if has_focus {
            self.paint_caret(ui, view, metrics);
        }
    }

    fn paint_band(&self, painter: &eframe::egui::Painter, p: &Palette, row: Rect, line: usize) {
        let Some(band) = self.band.as_ref().filter(|b| b.lines.contains(&line)) else {
            return;
        };
        let color = band.kind.map_or(p.rem, |kind| p.kind(kind));
        painter.rect_filled(row, 0.0, p.tint(color));
        let edge = Rect::from_min_size(row.min, vec2(3.0, row.height()));
        painter.rect_filled(edge, 0.0, color);
    }

    fn paint_caret(&self, ui: &Ui, view: Rect, metrics: &Metrics) {
        let p = metrics.palette;
        let line = self.buffer.line_of(self.cursor.head);
        let start = self.buffer.line_range(line).start;
        let text = self.buffer.line(line);
        let part = metrics.part(text, view.x_range(), self.scroll.x);
        let at = self.cursor.head - start;
        if !(part.bytes.start..=part.bytes.end).contains(&at) {
            return;
        }
        let x = part.x_of(text, at);
        let mut x = (f64::from(view.left() + PAD_X) - self.scroll.x + x) as f32;
        let top = self.top_of(view, line);
        let painter = ui.painter_at(view);
        if !self.composing.is_empty() {
            let font = code_font(CODE_SIZE);
            let galley = painter.layout_no_wrap(self.composing.clone(), font, p.text);
            let shape = Rect::from_min_size(pos2(x, top), vec2(galley.size().x, ROW));
            painter.rect_filled(shape, 0.0, p.raised);
            painter.hline(
                shape.x_range(),
                shape.bottom() - 2.0,
                Stroke::new(1.0, p.accent),
            );
            painter.galley(pos2(x, top + (ROW - galley.size().y) / 2.0), galley, p.text);
            x = shape.right();
        }
        let caret = Rect::from_min_size(pos2(x, top + 1.0), vec2(1.5, ROW - 2.0));
        let time = ui.input(|i| i.time);
        if (time / BLINK) as u64 % 2 == 0 {
            painter.rect_filled(caret, 0.0, p.accent);
        }
        let until_blink = BLINK - time % BLINK;
        ui.ctx().request_repaint_after_secs(until_blink as f32);
        ui.output_mut(|o| {
            o.ime = Some(IMEOutput {
                purpose: eframe::egui::IMEPurpose::Normal,
                rect: view,
                cursor_rect: caret,
                should_interrupt_composition: false,
            });
        });
    }
}

fn click_count(input: &eframe::egui::InputState) -> u8 {
    use eframe::egui::PointerButton::Primary;
    if input.pointer.button_triple_clicked(Primary) {
        3
    } else if input.pointer.button_double_clicked(Primary) {
        2
    } else {
        1
    }
}
