//! Scrolling for content that is painted row by row.
//!
//! egui's own scroll area keeps positions in `f32`, which is too coarse for
//! millions of rows, and it cannot keep two panes in step.

use eframe::egui::{
    pos2, CornerRadius, EventFilter, Id, Key, PointerButton, Rect, Response, Sense, Ui,
};

use crate::theme::palette;

const BAR: f32 = 11.0;
const MIN_HANDLE: f32 = 28.0;

/// How far the content is scrolled, in points.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Scroll {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Extent {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
}

impl Scroll {
    /// Handle the wheel and the scroll bars. Returns the part of `outer`
    /// that is left for the content.
    pub fn show(&mut self, ui: &Ui, id: Id, outer: Rect, content: Extent) -> Rect {
        let view = visible_part(outer, content);
        if ui.is_enabled() && ui.rect_contains_pointer(outer) {
            let wheel = ui.input(|i| i.smooth_scroll_delta());
            self.x -= f64::from(wheel.x);
            self.y -= f64::from(wheel.y);
        }
        self.clamp(view, content);
        if view.right() < outer.right() {
            let track = Rect::from_min_max(view.right_top(), pos2(outer.right(), view.bottom()));
            bar(
                ui,
                id.with("y"),
                track,
                Axis::Y,
                content.height,
                &mut self.y,
            );
        }
        if view.bottom() < outer.bottom() {
            let track = Rect::from_min_max(view.left_bottom(), pos2(view.right(), outer.bottom()));
            bar(ui, id.with("x"), track, Axis::X, content.width, &mut self.x);
        }
        view
    }

    /// Scroll with the keyboard while `response` has the focus.
    pub fn handle_keys(
        &mut self,
        ui: &Ui,
        response: &Response,
        view: Rect,
        content: Extent,
        row: f32,
    ) {
        if !response.has_focus() {
            return;
        }
        let arrows = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
        let page = f64::from(view.height() - row);
        let row = f64::from(row);
        let steps = [
            (Key::ArrowUp, 0.0, -row),
            (Key::ArrowDown, 0.0, row),
            (Key::ArrowLeft, -row * 2.0, 0.0),
            (Key::ArrowRight, row * 2.0, 0.0),
            (Key::PageUp, 0.0, -page),
            (Key::PageDown, 0.0, page),
            (Key::Home, 0.0, f64::NEG_INFINITY),
            (Key::End, 0.0, f64::INFINITY),
        ];
        ui.input(|i| {
            for (key, x, y) in steps {
                if i.modifiers.is_none() && i.key_pressed(key) {
                    self.x += x;
                    self.y += y;
                }
            }
        });
        self.clamp(view, content);
    }

    /// Scroll on while something is dragged past the top or bottom edge.
    pub fn follow_drag(&mut self, ui: &Ui, response: &Response, view: Rect, content: Extent) {
        if !response.dragged_by(PointerButton::Primary) {
            return;
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };
        let past = pointer.y - pointer.y.clamp(view.top(), view.bottom());
        if past != 0.0 {
            const SPEED: f32 = 12.0;
            let seconds = ui.input(|i| i.stable_dt).min(0.1);
            self.y += f64::from(past * SPEED * seconds);
            self.clamp(view, content);
            ui.ctx().request_repaint();
        }
    }

    /// The row at a height on screen, of `count`.
    pub fn row_at(&self, view: Rect, height: f32, y: f32, count: usize) -> usize {
        let row = (self.y + f64::from(y - view.top())) / f64::from(height);
        (row.max(0.0) as usize).min(count.saturating_sub(1))
    }

    pub fn clamp(&mut self, view: Rect, content: Extent) {
        let limit = |content: f64, view: f32| (content - f64::from(view)).max(0.0);
        self.x = self.x.clamp(0.0, limit(content.width, view.width()));
        self.y = self.y.clamp(0.0, limit(content.height, view.height()));
    }

    /// Rows of `height` that are at least partly inside a view.
    pub fn rows(&self, view: Rect, height: f32, count: usize) -> std::ops::Range<usize> {
        let height = f64::from(height);
        let first = (self.y / height).floor().max(0.0) as usize;
        let end = ((self.y + f64::from(view.height())) / height).ceil() as usize;
        first.min(count)..end.min(count)
    }

    /// Where a row's top edge is on screen.
    pub fn row_top(&self, view: Rect, height: f32, row: usize) -> f32 {
        view.top() + (row as f64 * f64::from(height) - self.y) as f32
    }

    /// Bring a row into view with some context above it.
    pub fn reveal_row(&mut self, view_height: f32, height: f32, row: usize) {
        let above = (view_height / 2.0 - height * 2.0).max(0.0);
        self.y = (row as f64 * f64::from(height) - f64::from(above)).max(0.0);
    }

    /// Bring a place in a line into view, with some of what is before it.
    pub fn reveal_x(&mut self, view_width: f32, x: f64) {
        let width = f64::from(view_width);
        if x < self.x || x > self.x + width * 0.9 {
            self.x = (x - width / 3.0).max(0.0);
        }
    }

    /// Scroll as little as possible to show a row completely.
    pub fn include_row(&mut self, view_height: f32, height: f32, row: usize) {
        let top = row as f64 * f64::from(height);
        let lowest = top + f64::from(height) - f64::from(view_height);
        self.y = self.y.max(lowest).min(top);
    }
}

fn visible_part(outer: Rect, content: Extent) -> Rect {
    let mut view = outer;
    let too_tall = |view: Rect| content.height > f64::from(view.height());
    let too_wide = |view: Rect| content.width > f64::from(view.width());
    if too_tall(view) {
        view.max.x -= BAR;
    }
    if too_wide(view) {
        view.max.y -= BAR;
        if too_tall(view) {
            view.max.x = outer.max.x - BAR;
        }
    }
    view
}

fn bar(ui: &Ui, id: Id, track: Rect, axis: Axis, content: f64, offset: &mut f64) {
    let along = |rect: Rect| match axis {
        Axis::X => rect.x_range(),
        Axis::Y => rect.y_range(),
    };
    let length = along(track).span();
    let handle = (f64::from(length) / content * f64::from(length)) as f32;
    let handle = handle.max(MIN_HANDLE).min(length);
    let travel = length - handle;
    let hidden = (content - f64::from(length)).max(1.0);
    let start = along(track).min + (*offset / hidden) as f32 * travel;

    let response = ui.interact(track, id, Sense::click_and_drag());
    if let Some(pointer) = response.interact_pointer_pos() {
        let at = match axis {
            Axis::X => pointer.x,
            Axis::Y => pointer.y,
        };
        let grab_id = id.with("grab");
        if ui.input(|i| i.pointer.any_pressed()) {
            // On the handle, keep hold of that spot; beside it, jump there.
            let inside = at - start;
            let grab = if (0.0..=handle).contains(&inside) {
                inside
            } else {
                handle / 2.0
            };
            ui.data_mut(|d| d.insert_temp(grab_id, grab));
        }
        let grab: f32 = ui.data(|d| d.get_temp(grab_id)).unwrap_or(handle / 2.0);
        let share = (at - grab - along(track).min) / travel.max(1.0);
        *offset = f64::from(share.clamp(0.0, 1.0)) * hidden;
    }

    let start = along(track).min + (*offset / hidden) as f32 * travel;
    let shape = match axis {
        Axis::X => Rect::from_x_y_ranges(start..=start + handle, track.y_range()),
        Axis::Y => Rect::from_x_y_ranges(track.x_range(), start..=start + handle),
    };
    let p = palette(ui);
    let is_active = response.hovered() || response.is_pointer_button_down_on();
    let color = if is_active { p.faint } else { p.line };
    ui.painter()
        .rect_filled(shape.shrink(3.0), CornerRadius::same(3), color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    #[test]
    fn rows_far_down_stay_exact() {
        let view = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 200.0));
        let row = 40_000_000;
        let mut scroll = Scroll::default();
        scroll.include_row(200.0, 20.0, row);
        assert_eq!(scroll.rows(view, 20.0, row + 1), row - 9..row + 1);
        assert_eq!(scroll.row_top(view, 20.0, row), 180.0);
        // Already visible: nothing moves.
        let before = scroll;
        scroll.include_row(200.0, 20.0, row - 5);
        assert_eq!(scroll, before);
    }

    #[test]
    fn a_bar_can_make_the_other_one_necessary() {
        let outer = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
        let part = |width, height| visible_part(outer, Extent { width, height }).size();
        assert_eq!(part(100.0, 100.0), vec2(100.0, 100.0));
        assert_eq!(part(100.0, 101.0), vec2(89.0, 89.0));
        assert_eq!(part(10.0, 101.0), vec2(89.0, 100.0));
    }
}
