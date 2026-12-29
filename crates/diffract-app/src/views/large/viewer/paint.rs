//! Drawing the rows of a file and handling the mouse and the keyboard.

use std::ops::Range;

use diffract_bigfile::{Extent as FileExtent, Row};
use eframe::egui::{
    pos2, Align2, CursorIcon, Event, Id, Key, Modifiers, Painter, Rect, Response, Role, Sense,
    Stroke, Ui, WidgetInfo,
};

use super::pane::{floor_char, FilePane, ROW};
use crate::app::Action;
use crate::code::{LineLook, SelectedPart, Selection, ShownLine, TextPos};
use crate::format::count;
use crate::theme::{code_font, palette, Palette, CODE_SIZE};
use crate::widgets::Extent;

const PAD: f32 = 10.0;

impl FilePane {
    /// Draw the text into `rect`. Returns whether the pane is being used.
    pub(super) fn show_text(
        &mut self,
        ui: &Ui,
        id: Id,
        rect: Rect,
        name: &str,
        actions: &mut Vec<Action>,
    ) -> bool {
        let p = palette(ui);
        ui.painter().rect_filled(rect, 0.0, p.bg);
        let char_width = ui.fonts_mut(|f| f.glyph_width(&code_font(CODE_SIZE), '0'));
        let extent = self.file.extent();
        let digits = count(extent.lines).len().max(3) as f32;
        let (gutter, body) = rect.split_left_right_at_x(rect.left() + digits * char_width + 22.0);
        let rows = usize::try_from(extent.rows).unwrap_or(usize::MAX);
        let content = Extent {
            width: f64::from(self.widest as f32 * char_width + PAD * 2.0 + 20.0),
            height: rows as f64 * f64::from(ROW) + 24.0,
        };

        let view = self.scroll.show(ui, id.with("scroll"), body, content);
        self.follow_target(view, char_width, &extent);
        let response = ui.interact(view, id, Sense::click_and_drag());
        let response = response.on_hover_cursor(CursorIcon::Text);
        response.widget_info(|| WidgetInfo::labeled(Role::Document, true, name));
        self.scroll.handle_keys(ui, &response, view, content, ROW);
        self.scroll.follow_drag(ui, &response, view, content);
        let shown = self.scroll.rows(view, ROW, rows);
        self.load(shown.start as u64..shown.end as u64);

        let painter = ui.painter_at(view);
        self.handle_selection(ui, &response, view, &painter, &extent, actions);
        self.paint_gutter(ui, gutter, view);
        for (index, row) in self.loaded() {
            let top = self.scroll.row_top(view, ROW, index);
            let line = Rect::from_x_y_ranges(view.x_range(), top..=top + ROW);
            self.paint_row(&painter, p, line, index, row);
        }
        response.has_focus() || response.is_pointer_button_down_on()
    }

    fn handle_selection(
        &mut self,
        ui: &Ui,
        response: &Response,
        view: Rect,
        painter: &Painter,
        extent: &FileExtent,
        actions: &mut Vec<Action>,
    ) {
        let mut selection = self.selection;
        selection.follow_pointer(ui, response, |pointer| {
            let line = self
                .scroll
                .row_at(view, ROW, pointer.y, extent.rows as usize);
            let Some(row) = self.loaded_row(line) else {
                return (TextPos { line, byte: 0 }, "");
            };
            let shown = self.lay_out(painter, palette(ui), view, &row.text);
            let byte = shown.byte_at(pointer.x);
            (TextPos { line, byte }, row.text.as_str())
        });
        if response.has_focus() {
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
                selection = Selection::all(extent.rows as usize);
            }
            if ui.input(|i| i.events.contains(&Event::Copy)) {
                match self.selected_text() {
                    Some(Ok(text)) => ui.ctx().copy_text(text),
                    Some(Err(problem)) => actions.push(Action::Tell(problem)),
                    None => {}
                }
            }
        }
        self.selection = selection;
        response.context_menu(|ui| {
            ui.add_enabled_ui(!self.selection.is_empty(), |ui| {
                if !ui.button("Copy selection").clicked() {
                    return;
                }
                actions.extend(self.selected_text().map(|text| match text {
                    Ok(text) => Action::Copy {
                        text,
                        message: "Selection copied".into(),
                    },
                    Err(problem) => Action::Tell(problem),
                }));
            });
        });
    }

    fn paint_gutter(&self, ui: &Ui, gutter: Rect, view: Rect) {
        let p = palette(ui);
        let edge = Stroke::new(1.0, p.line_soft);
        ui.painter()
            .vline(gutter.right() - 0.5, gutter.y_range(), edge);
        let visible = Rect::from_x_y_ranges(gutter.x_range(), view.y_range());
        let painter = ui.painter_at(visible);
        for (index, row) in self.loaded() {
            // Only the first piece of a long line has its number.
            if row.is_continued {
                continue;
            }
            let middle = self.scroll.row_top(view, ROW, index) + ROW / 2.0;
            painter.text(
                pos2(gutter.right() - 10.0, middle),
                Align2::RIGHT_CENTER,
                count(row.line + 1),
                code_font(CODE_SIZE - 1.0),
                p.faint,
            );
        }
    }

    fn paint_row(
        &self,
        painter: &Painter,
        p: &'static Palette,
        line: Rect,
        index: usize,
        row: &Row,
    ) {
        if let Some(marked) = &self.marked {
            let end = row.offset + row.text.len() as u64;
            if row.offset < marked.end && end > marked.start {
                painter.rect_filled(line, 0.0, p.selected);
            }
        }
        let shown = self.lay_out(painter, p, line, &row.text);
        let fill = |bytes: Range<usize>, has_break: bool, color| {
            let span = shown.span(&SelectedPart { bytes, has_break });
            let shape = Rect::from_x_y_ranges(span, line.y_range());
            painter.rect_filled(shape, 2, color);
        };
        if let Some(found) = &self.found {
            let current = self.current_hit().map(|hit| hit.offset);
            for hit in found.query.find_in(&row.text) {
                let is_current = current == Some(row.offset + hit.start as u64);
                let color = if is_current { p.accent } else { p.modified };
                fill(hit, false, p.mark(color));
            }
        }
        if let Some(part) = self.selection.part_of(index, row.text.len()) {
            let bytes = floor_char(&row.text, part.bytes.start)..part.bytes.end;
            fill(bytes, part.has_break, p.text_selection);
        }
        let middle = line.center().y - shown.galley.size().y / 2.0;
        painter.galley(pos2(shown.left, middle), shown.galley, p.text);
    }

    fn lay_out<'t>(
        &self,
        painter: &Painter,
        p: &'static Palette,
        view: Rect,
        text: &'t str,
    ) -> ShownLine<'t> {
        let look = LineLook {
            palette: p,
            font: code_font(CODE_SIZE),
            emphasis: None,
            needle: "",
            opacity: 1.0,
        };
        ShownLine {
            text,
            galley: painter.layout_job(look.job(text)),
            left: (f64::from(view.left() + PAD) - self.scroll.x) as f32,
        }
    }
}
