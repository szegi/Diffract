use diffract_core::{ChangeKind, InlineLine, Session, Side};
use eframe::egui::{CursorIcon, Rect, Role, Sense, Ui, WidgetInfo};

use super::line::{differing_part, LineCell, LinePainter, ROW};
use super::{char_width, paint_heading, rail_marks, DiffViews, LineAt, Pane, HEAD};
use crate::app::Action;
use crate::code::TextPos;
use crate::model::Model;
use crate::widgets::{rail, Extent, RailScale, RAIL_WIDTH};

const GUTTER: f32 = 98.0;
const LEFT_NUMBER: f32 = 44.0;
const RIGHT_NUMBER: f32 = 88.0;

impl DiffViews {
    pub(super) fn show_inline(&mut self, ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
        let (Some(session), Some(comparison)) = (model.session(), &model.comparison) else {
            return;
        };
        let area = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(area);
        let (head, below) = area.split_top_bottom_at_y(area.top() + HEAD);
        paint_heading(ui, head, model, &Side::BOTH);
        let (body, strip) = below.split_left_right_at_x(area.right() - RAIL_WIDTH);

        let widest = comparison.widest.left.max(comparison.widest.right);
        let content = Extent {
            width: f64::from(widest as f32 * char_width(ui) + GUTTER + 60.0),
            height: session.inline_count() as f64 * f64::from(ROW) + 24.0,
        };
        if let Some(line) = self.take_reveal(ui).and_then(|c| session.change_inline(c)) {
            self.inline.reveal_row(body.height(), ROW, line);
            if let Some(cell) = session.inline_line(line).and_then(|at| cell(session, at)) {
                let width = body.width() - GUTTER;
                self.inline.reveal_x(width, cell.place(char_width(ui)));
            }
        }
        let flash = self.flash_strength(ui);
        let lines = LinePainter::new(ui, model, flash);
        ui.painter().rect_filled(body, 0.0, lines.palette.bg);

        let id = ui.scope_id().with("inline");
        let view = self.inline.show(ui, id.with("scroll"), body, content);
        let response = ui.interact(view, id, Sense::click_and_drag());
        let response = response.on_hover_cursor(CursorIcon::Text);
        response.widget_info(|| WidgetInfo::labeled(Role::Document, true, "All lines"));
        self.inline.handle_keys(ui, &response, view, content, ROW);

        self.inline.follow_drag(ui, &response, view, content);

        let painter = ui.painter_at(view);
        let scroll = self.inline;
        self.handle_selection(ui, &response, session, Pane::Inline, |pointer| {
            let line = scroll.row_at(view, ROW, pointer.y, session.inline_count());
            let cell = session.inline_line(line).and_then(|at| cell(session, at));
            let byte = cell.map_or(0, |cell| {
                lines.byte_at(&painter, view, &cell, scroll.x, pointer.x)
            });
            TextPos { line, byte }
        });
        for index in self.inline.rows(view, ROW, session.inline_count()) {
            let top = self.inline.row_top(view, ROW, index);
            let rect = Rect::from_x_y_ranges(view.x_range(), top..=top + ROW);
            let Some(at) = session.inline_line(index) else {
                break;
            };
            let numbers = numbers(session, at);
            if let Some(cell) = cell(session, at) {
                let cell = LineCell {
                    numbers: &numbers,
                    selected: self.selected_part(Pane::Inline, index, cell.line),
                    ..cell
                };
                lines.paint(&painter, rect, &cell, self.inline.x);
            }
        }

        let at = response.hover_pos().and_then(|pointer| {
            let row = self.inline.row_at(view, ROW, pointer.y, usize::MAX);
            let line = session.inline_line(row)?;
            Some(LineAt {
                row: line.row,
                side: line.only.unwrap_or(Side::Right),
            })
        });
        self.handle_pointer(&response, at, model, actions);

        rail(
            ui,
            id.with("rail"),
            strip,
            RailScale {
                rows: session.inline_count(),
                view_height: view.height(),
                content,
            },
            rail_marks(model, |change| session.change_inline(change)),
            &mut self.inline.y,
        );
    }
}

fn numbers(session: &Session, at: InlineLine) -> [(f32, Option<usize>); 2] {
    let number = |side: Side| {
        let is_shown = at.only.is_none_or(|only| only == side);
        session.line_number(at.row, side).filter(|_| is_shown)
    };
    [
        (LEFT_NUMBER, number(Side::Left)),
        (RIGHT_NUMBER, number(Side::Right)),
    ]
}

fn cell(session: &Session, at: InlineLine) -> Option<LineCell<'_>> {
    let side = at.only.unwrap_or(Side::Right);
    let line = session.line(at.row, side)?;
    let kind = line.owner.change().map(|c| session.cmp.changes[c].kind);
    // A changed value is its old line and its new line.
    let shown_kind = match (kind, at.only) {
        (Some(ChangeKind::Modified), Some(Side::Left)) => Some(ChangeKind::Removed),
        (Some(ChangeKind::Modified), Some(Side::Right)) => Some(ChangeKind::Added),
        _ => kind,
    };
    let sign = match (kind, at.only) {
        (Some(_), Some(Side::Left)) => '−',
        (Some(_), Some(Side::Right)) => '+',
        _ => ' ',
    };
    let other = at.only.and_then(|only| session.line(at.row, only.other()));
    let emphasis = other
        .filter(|other| kind.is_some() && other.owner == line.owner)
        .and_then(|other| differing_part(line.text, other.text));
    Some(LineCell {
        line,
        numbers: &[],
        gutter: GUTTER,
        sign: Some(sign),
        kind: shown_kind,
        emphasis,
        selected: None,
    })
}
