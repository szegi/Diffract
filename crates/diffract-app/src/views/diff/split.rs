use diffract_core::{ChangeKind, Session, Side};
use eframe::egui::{pos2, CursorIcon, Rect, Role, Sense, Ui, WidgetInfo};

use super::line::{differing_part, LineCell, LinePainter, ROW};
use super::{char_width, paint_heading, rail_marks, DiffViews, LineAt, Pane, HEAD};
use crate::app::Action;
use crate::code::TextPos;
use crate::model::Model;
use crate::theme::palette;
use crate::widgets::{rail, Extent, RailScale, Scroll, RAIL_WIDTH};

const GUTTER: f32 = 54.0;

/// What both sides are drawn from.
struct Shown<'s> {
    model: &'s Model,
    session: &'s Session,
    lines: LinePainter<'s>,
}

impl DiffViews {
    pub(super) fn show_split(&mut self, ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
        let Some(session) = model.session() else {
            return;
        };
        let area = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(area);
        let side_width = ((area.width() - RAIL_WIDTH) / 2.0).floor();
        let panes = diffract_core::Sides::new(
            Rect::from_min_max(area.min, pos2(area.left() + side_width, area.bottom())),
            Rect::from_min_max(pos2(area.right() - side_width, area.top()), area.max),
        );
        if let Some(change) = self.take_reveal(ui) {
            if let Some(&Some(row)) = session.cmp.change_rows.get(change) {
                let mut scroll = Scroll::default();
                scroll.reveal_row(area.height() - HEAD, ROW, row);
                self.split_y = scroll.y;
                for side in Side::BOTH {
                    if let Some((_, cell)) = cell(session, row, side) {
                        let mut scroll = Scroll {
                            x: self.split_x[side],
                            ..Scroll::default()
                        };
                        let width = panes[side].width() - GUTTER;
                        scroll.reveal_x(width, cell.place(char_width(ui)));
                        self.split_x[side] = scroll.x;
                    }
                }
            }
        }
        let flash = self.flash_strength(ui);
        let shown = Shown {
            model,
            session,
            lines: LinePainter::new(ui, model, flash),
        };
        let mut view_height = area.height() - HEAD;
        for side in Side::BOTH {
            let height = self.show_side(ui, &shown, side, panes[side], actions);
            view_height = view_height.min(height);
        }

        let strip = Rect::from_min_max(
            pos2(panes.left.right(), area.top() + HEAD),
            pos2(panes.right.left(), area.bottom()),
        );
        ui.painter()
            .rect_filled(strip.with_min_y(area.top()), 0.0, palette(ui).surface);
        rail(
            ui,
            ui.scope_id().with("split rail"),
            strip,
            RailScale {
                rows: session.cmp.rows.len(),
                view_height,
                content: extent(ui, model, session, Side::Left),
            },
            rail_marks(model, |change| session.cmp.change_rows[change]),
            &mut self.split_y,
        );
    }

    /// Draw one document. Returns the height of the visible lines.
    fn show_side(
        &mut self,
        ui: &Ui,
        shown: &Shown,
        side: Side,
        area: Rect,
        actions: &mut Vec<Action>,
    ) -> f32 {
        let Shown {
            model,
            session,
            lines,
        } = shown;
        let (head, body) = area.split_top_bottom_at_y(area.top() + HEAD);
        paint_heading(ui, head, model, &[side]);
        ui.painter().rect_filled(body, 0.0, lines.palette.bg);

        let id = ui.scope_id().with(("split", side));
        let content = extent(ui, model, session, side);
        let mut scroll = Scroll {
            x: self.split_x[side],
            y: self.split_y,
        };
        let view = scroll.show(ui, id.with("scroll"), body, content);
        let response = ui.interact(view, id, Sense::click_and_drag());
        let response = response.on_hover_cursor(CursorIcon::Text);
        response.widget_info(|| {
            let label = format!("{} lines", side.name());
            WidgetInfo::labeled(Role::Document, true, label)
        });
        scroll.handle_keys(ui, &response, view, content, ROW);
        scroll.follow_drag(ui, &response, view, content);
        self.split_x[side] = scroll.x;
        self.split_y = scroll.y;

        let painter = ui.painter_at(view);
        let pane = Pane::Split(side);
        let count = session.cmp.rows.len();
        self.handle_selection(ui, &response, session, pane, |pointer| {
            let line = scroll.row_at(view, ROW, pointer.y, count);
            let byte = cell(session, line, side).map_or(0, |(_, cell)| {
                lines.byte_at(&painter, view, &cell, scroll.x, pointer.x)
            });
            TextPos { line, byte }
        });
        for row in scroll.rows(view, ROW, count) {
            let top = scroll.row_top(view, ROW, row);
            let rect = Rect::from_x_y_ranges(view.x_range(), top..=top + ROW);
            match cell(session, row, side) {
                Some((number, cell)) => {
                    let cell = LineCell {
                        numbers: &[(GUTTER - 10.0, Some(number))],
                        selected: self.selected_part(pane, row, cell.line),
                        ..cell
                    };
                    lines.paint(&painter, rect, &cell, scroll.x);
                }
                None => lines.paint_gap(&painter, rect, GUTTER),
            }
        }

        let at = response.hover_pos().map(|pointer| {
            let row = scroll.row_at(view, ROW, pointer.y, usize::MAX);
            LineAt { row, side }
        });
        let is_ours = self.menu_line.is_none_or(|line| line.side == side);
        if is_ours || response.secondary_clicked() || at.is_some() {
            self.handle_pointer(&response, at, model, actions);
        }
        view.height()
    }
}

fn cell(session: &Session, row: usize, side: Side) -> Option<(usize, LineCell<'_>)> {
    let line = session.line(row, side)?;
    let number = session.line_number(row, side)?;
    let owner = line.owner.change();
    let kind = owner.map(|change| session.cmp.changes[change].kind);
    let other = session.line(row, side.other());
    // Both lines show the same difference: mark the characters that differ.
    let is_comparable = matches!(kind, Some(ChangeKind::Modified | ChangeKind::Renamed));
    let emphasis = other
        .filter(|other| is_comparable && other.owner == line.owner)
        .and_then(|other| differing_part(line.text, other.text));
    let cell = LineCell {
        line,
        numbers: &[],
        gutter: GUTTER,
        sign: None,
        kind,
        emphasis,
        selected: None,
    };
    Some((number, cell))
}

fn extent(ui: &Ui, model: &Model, session: &Session, side: Side) -> Extent {
    let widest = model.comparison.as_ref().map_or(0, |c| c.widest[side]);
    Extent {
        width: f64::from(widest as f32 * char_width(ui) + GUTTER + 40.0),
        height: session.cmp.rows.len() as f64 * f64::from(ROW) + 24.0,
    }
}
