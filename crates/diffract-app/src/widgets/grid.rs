//! A table of any length: a fixed header, a fixed first column, and only the
//! visible cells drawn.

use eframe::egui::{pos2, vec2, CursorIcon, Id, Painter, Rect, Response, Sense, Stroke, Ui};

use super::scroll::{Extent, Scroll};
use crate::theme::palette;

pub const GRID_ROW: f32 = 31.0;
const HEAD: f32 = 31.0;
const PAD: f32 = 10.0;

pub struct GridSpec<'g> {
    pub id: Id,
    pub widths: &'g [f32],
    pub rows: usize,
}

/// A place in the grid. Row `None` is the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellPlace {
    pub row: Option<usize>,
    pub column: usize,
}

pub struct GridCell<'g> {
    pub painter: &'g Painter,
    pub place: CellPlace,
    /// The whole cell.
    pub rect: Rect,
    /// The part for text.
    pub inner: Rect,
    pub is_hovered: bool,
}

pub struct GridResponse {
    pub response: Response,
    pub hovered: Option<CellPlace>,
}

impl GridResponse {
    pub fn clicked(&self) -> Option<CellPlace> {
        self.hovered.filter(|_| self.response.clicked())
    }
}

/// Draw a grid; `paint` draws one cell.
pub fn grid(
    ui: &Ui,
    outer: Rect,
    scroll: &mut Scroll,
    spec: &GridSpec,
    mut paint: impl FnMut(&GridCell),
) -> GridResponse {
    let p = palette(ui);
    let (head, body) = outer.split_top_bottom_at_y(outer.top() + HEAD);
    let content = Extent {
        width: spec.widths.iter().map(|width| f64::from(*width)).sum(),
        height: spec.rows as f64 * f64::from(GRID_ROW) + 24.0,
    };
    let view = scroll.show(ui, spec.id.with("scroll"), body, content);
    let head = Rect::from_x_y_ranges(view.x_range(), head.y_range());
    let response = ui.interact(head.union(view), spec.id, Sense::click());
    if response.clicked() {
        response.request_focus();
    }
    scroll.handle_keys(ui, &response, view, content, GRID_ROW);

    let columns = Columns {
        widths: spec.widths,
        left: view.left(),
        scrolled: scroll.x as f32,
    };
    let rows = scroll.rows(view, GRID_ROW, spec.rows);
    let row_rect = |row: Option<usize>| match row {
        None => head,
        Some(row) => {
            let top = scroll.row_top(view, GRID_ROW, row);
            Rect::from_x_y_ranges(view.x_range(), top..=top + GRID_ROW)
        }
    };
    let hovered = response.hover_pos().and_then(|pointer| {
        let is_head = head.contains(pointer);
        let row = (!is_head).then(|| row_at(scroll, view, pointer.y));
        let column = columns.at(pointer.x)?;
        let is_inside = row.is_none_or(|row| row < spec.rows);
        is_inside.then_some(CellPlace { row, column })
    });

    let line = Stroke::new(1.0, p.line_soft);
    ui.painter().rect_filled(outer, 0.0, p.bg);
    ui.painter().rect_filled(head, 0.0, p.surface);
    // The scrolling columns first, then the fixed one over them.
    for is_fixed in [false, true] {
        for row in rows.clone().map(Some).chain([None]) {
            let area = row_rect(row);
            let clip = if row.is_none() { head } else { view };
            for (column, x_range) in columns.visible(view) {
                if (column == 0) != is_fixed {
                    continue;
                }
                let rect = Rect::from_x_y_ranges(x_range, area.y_range());
                let clip = if is_fixed {
                    clip
                } else {
                    Rect::from_min_max(pos2(view.left() + spec.widths[0], clip.top()), clip.max)
                };
                let painter = ui.painter_at(rect.intersect(clip));
                let place = CellPlace { row, column };
                paint(&GridCell {
                    painter: &painter,
                    place,
                    rect,
                    inner: rect.shrink2(vec2(PAD, 0.0)),
                    is_hovered: hovered == Some(place),
                });
                painter.vline(rect.right() - 0.5, rect.y_range(), line);
                painter.hline(rect.x_range(), rect.bottom() - 0.5, line);
            }
        }
    }
    let edge = Stroke::new(1.0, p.line);
    ui.painter()
        .hline(outer.x_range(), head.bottom() - 0.5, edge);
    GridResponse { response, hovered }
}

impl GridResponse {
    pub fn show_hand(self) -> GridResponse {
        GridResponse {
            response: self.response.on_hover_cursor(CursorIcon::PointingHand),
            ..self
        }
    }
}

fn row_at(scroll: &Scroll, view: Rect, y: f32) -> usize {
    let y = scroll.y + f64::from(y - view.top());
    (y / f64::from(GRID_ROW)).max(0.0) as usize
}

struct Columns<'g> {
    widths: &'g [f32],
    left: f32,
    scrolled: f32,
}

impl Columns<'_> {
    fn ranges(&self) -> impl Iterator<Item = (usize, std::ops::RangeInclusive<f32>)> + '_ {
        let mut next = self.left;
        self.widths.iter().enumerate().map(move |(column, width)| {
            let start = next;
            next += width;
            if column == 0 {
                (column, start..=start + width)
            } else {
                (
                    column,
                    start - self.scrolled..=start + width - self.scrolled,
                )
            }
        })
    }

    fn visible(
        &self,
        view: Rect,
    ) -> impl Iterator<Item = (usize, std::ops::RangeInclusive<f32>)> + '_ {
        self.ranges()
            .filter(move |(_, range)| *range.end() > view.left() && *range.start() < view.right())
    }

    fn at(&self, x: f32) -> Option<usize> {
        // The fixed column comes first, so it wins where it covers another.
        let mut ranges = self.ranges();
        ranges
            .find(|(_, range)| range.contains(&x))
            .map(|(column, _)| column)
    }
}

/// Column widths that share the room between a smallest and a largest width.
pub fn share_width(room: f32, columns: usize, least: f32, most: f32) -> f32 {
    (room / columns.max(1) as f32).clamp(least, most)
}
