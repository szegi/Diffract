use diffract_core::{Change, Session};
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    pos2, vec2, Color32, EventFilter, Key, Rect, Role, Sense, Stroke, StrokeKind, TextFormat, Ui,
    WidgetInfo,
};

use super::Sidebar;
use crate::app::Action;
use crate::code::append_text;
use crate::format::count;
use crate::model::labels::{change_label, group_label, path_label, value_parts, Part};
use crate::model::{ListRow, Model};
use crate::theme::{bold_font, code_font, palette, ui_font, Palette, SMALL_SIZE, TINY_SIZE};
use crate::widgets::text::{paint_line, paint_path, simple};
use crate::widgets::{Extent, Icon};

const ITEM: f32 = 58.0;

impl Sidebar {
    /// Scroll a row into view and return where its left end is.
    #[cfg(test)]
    pub fn bring_row(&mut self, row: usize) -> eframe::egui::Pos2 {
        let area = self.area.expect("the list is on screen");
        self.scroll.include_row(area.height(), ITEM, row);
        let top = self.scroll.row_top(area, ITEM, row);
        pos2(area.left(), top + ITEM / 2.0)
    }

    /// How far the list is scrolled, and the height it is drawn with.
    #[cfg(test)]
    pub fn list_position(&self) -> (f64, f64) {
        let area = self.area.expect("the list is on screen");
        (self.scroll.y, f64::from(area.height()))
    }

    pub(super) fn show_list(&mut self, ui: &mut Ui, model: &mut Model, actions: &mut Vec<Action>) {
        let area = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(area);
        #[cfg(test)]
        {
            self.area = Some(area);
        }
        let mode = model.settings.list_mode;
        let Some(comparison) = model.comparison.clone() else {
            return;
        };
        let Some(session) = comparison.session() else {
            return;
        };
        if let Some(change) = self.reveal {
            // Until the list keeps its height.
            if self.revealed_at.replace(area.height()) == Some(area.height()) {
                self.reveal = None;
            } else {
                ui.ctx().request_repaint();
            }
            if let Some(row) = model.changes.row_of(change, session, mode) {
                self.scroll.include_row(area.height(), ITEM, row);
            }
        }
        let rows = model.changes.rows();
        let content = Extent {
            width: 0.0,
            height: rows.len() as f64 * f64::from(ITEM),
        };
        let id = ui.scope_id().with("differences");
        let view = self.scroll.show(ui, id.with("scroll"), area, content);
        let response = ui.interact(view, id, Sense::click());
        response.widget_info(|| {
            let label = format!("Differences, {}", rows.len());
            WidgetInfo::labeled(Role::ListBox, true, label)
        });
        if response.has_focus() {
            handle_keys(ui, id, model, actions);
        }

        let pointed = response.hover_pos().map(|pointer| {
            let y = self.scroll.y + f64::from(pointer.y - view.top());
            (y / f64::from(ITEM)) as usize
        });
        let painter = ItemPainter {
            ui,
            palette: palette(ui),
            session,
            model,
            has_focus: response.has_focus(),
        };
        for index in self.scroll.rows(view, ITEM, rows.len()) {
            let top = self.scroll.row_top(view, ITEM, index);
            let rect = Rect::from_x_y_ranges(view.x_range(), top..=top + ITEM);
            let is_hovered = pointed == Some(index);
            painter.paint(view, rect, rows[index], is_hovered);
        }

        let Some(row) = pointed.and_then(|index| rows.get(index)) else {
            return;
        };
        if response.clicked() {
            response.request_focus();
            actions.push(match row {
                ListRow::Group(group) => Action::ToggleGroup(*group),
                ListRow::Change { change, .. } => Action::Select(comparison.change_id(*change)),
            });
        }
        response.on_hover_text_at_pointer(path_label(painter.path(*row)));
    }
}

fn handle_keys(ui: &Ui, id: eframe::egui::Id, model: &Model, actions: &mut Vec<Action>) {
    let arrows = EventFilter {
        vertical_arrows: true,
        ..EventFilter::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
    let selected = model.changes.selected();
    let selected = selected.and_then(|index| model.change_id(index));
    ui.input(|i| {
        if !i.modifiers.is_none() {
            return;
        }
        let keys = [
            (Key::ArrowDown, Some(Action::Step(1))),
            (Key::ArrowUp, Some(Action::Step(-1))),
            (Key::Home, Some(Action::SelectFirst)),
            (Key::End, Some(Action::SelectLast)),
            (Key::Enter, selected.map(Action::Select)),
        ];
        for (key, action) in keys {
            if i.key_pressed(key) {
                actions.extend(action);
            }
        }
    });
}

struct ItemPainter<'i> {
    ui: &'i Ui,
    palette: &'i Palette,
    session: &'i Session,
    model: &'i Model,
    has_focus: bool,
}

impl ItemPainter<'_> {
    fn path(&self, row: ListRow) -> &str {
        match row {
            ListRow::Group(index) => {
                let id = self.model.changes.group(index).id;
                &self.session.groups.get(id).path
            }
            ListRow::Change { change, .. } => self.session.cmp.changes[change].path(),
        }
    }

    fn paint(&self, view: Rect, rect: Rect, row: ListRow, is_hovered: bool) {
        let p = self.palette;
        let painter = self.ui.painter_at(view);
        let selected = self.model.changes.selected();
        let (example, is_child, is_selected) = match row {
            ListRow::Group(index) => {
                let group = self.model.changes.group(index);
                let holds = selected.is_some_and(|s| group.members.contains(&s));
                (group.members[0], false, holds && !group.is_open)
            }
            ListRow::Change {
                change,
                is_in_group,
            } => (change, is_in_group, selected == Some(change)),
        };
        let change = &self.session.cmp.changes[example];
        if is_child {
            painter.rect_filled(rect, 0.0, p.bg.gamma_multiply(0.4));
        }
        if is_selected || is_hovered {
            let fill = if is_selected { p.raised } else { p.hover };
            painter.rect_filled(rect, 0.0, fill);
        }
        if is_selected {
            let edge = if self.has_focus {
                Stroke::new(2.0, p.accent)
            } else {
                Stroke::new(1.0, p.line)
            };
            painter.rect_stroke(rect, 0.0, edge, StrokeKind::Inside);
        }
        let indent = if is_child { 18.0 } else { 0.0 };
        let left = rect.left() + indent;
        let bar = Rect::from_min_max(
            pos2(left, rect.top() + 8.0),
            pos2(left + 3.0, rect.bottom() - 8.0),
        );
        painter.rect_filled(bar, 1, p.kind(change.kind));

        let inside = Rect::from_min_max(
            pos2(left + 14.0, rect.top() + 8.0),
            pos2(rect.right() - 12.0, rect.bottom() - 8.0),
        );
        let (top, bottom) = inside.split_top_bottom_at_fraction(0.5);
        match row {
            ListRow::Group(index) => self.paint_group(&painter, top, bottom, index, change),
            ListRow::Change { .. } => self.paint_change(&painter, top, bottom, change),
        }
        painter.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, p.line_soft),
        );
    }

    fn paint_group(
        &self,
        painter: &eframe::egui::Painter,
        top: Rect,
        bottom: Rect,
        index: usize,
        example: &Change,
    ) {
        let p = self.palette;
        let group = self.model.changes.group(index);
        let arrow = if group.is_open {
            Icon::Open
        } else {
            Icon::Closed
        };
        arrow.paint(painter, top.left_center() + vec2(5.0, 0.0), p.muted);
        let size = group.members.len();
        let color = p.kind(example.kind);
        let left = paint_right(painter, top, &count(size), bold_font(SMALL_SIZE), color);
        let info = self.session.groups.get(group.id);
        let room = Rect::from_min_max(top.min + vec2(16.0, 0.0), pos2(left - 8.0, top.bottom()));
        paint_path(painter, room, &info.path, code_font(SMALL_SIZE), p.text);
        let label = group_label(info, example, size);
        paint_line(painter, bottom, simple(&label, ui_font(SMALL_SIZE), p.text));
    }

    fn paint_change(
        &self,
        painter: &eframe::egui::Painter,
        top: Rect,
        bottom: Rect,
        change: &Change,
    ) {
        let p = self.palette;
        let color = if change.invisible.is_some() {
            p.accent
        } else {
            p.kind(change.kind)
        };
        let label = change_label(change);
        let left = paint_right(painter, top, label, ui_font(11.0), color);
        let room = top.with_max_x(left - 8.0);
        let path = path_label(change.path());
        paint_path(painter, room, path, code_font(SMALL_SIZE), p.text);
        paint_line(painter, bottom, values(p, change));
    }
}

/// Draw text at the right end of `rect`. Returns where it starts.
fn paint_right(
    painter: &eframe::egui::Painter,
    rect: Rect,
    text: &str,
    font: eframe::egui::FontId,
    color: Color32,
) -> f32 {
    let galley = painter.layout_no_wrap(text.to_string(), font, color);
    let at = pos2(
        rect.right() - galley.size().x,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(at, galley, color);
    at.x
}

fn values(p: &Palette, change: &Change) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (part, text) in value_parts(change) {
        let (font, color) = match part {
            Part::Plain => (code_font(TINY_SIZE), p.muted),
            Part::Old => (code_font(TINY_SIZE), p.rem),
            Part::New => (code_font(TINY_SIZE), p.add),
            Part::Key => (code_font(TINY_SIZE), p.text),
            Part::Link => (ui_font(TINY_SIZE), p.faint),
            Part::Delta => (ui_font(TINY_SIZE), delta_color(p, &text)),
        };
        append_text(&mut job, &text, &TextFormat::simple(font, color));
    }
    job
}

pub(super) fn delta_color(p: &Palette, delta: &str) -> Color32 {
    match delta.trim_start().chars().next() {
        Some('+') => p.add,
        Some('−') => p.rem,
        _ => p.muted,
    }
}
