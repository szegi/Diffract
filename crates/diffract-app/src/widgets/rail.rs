//! The overview strip beside a diff: every difference at once.

use diffract_core::ChangeKind;
use eframe::egui::{pos2, Id, Rect, Sense, Stroke, Ui};

use super::scroll::Extent;
use crate::theme::palette;

pub const RAIL_WIDTH: f32 = 20.0;

pub struct RailMark {
    pub row: usize,
    pub kind: ChangeKind,
    pub is_selected: bool,
}

/// The size of what the strip stands for.
pub struct RailScale {
    pub rows: usize,
    pub view_height: f32,
    pub content: Extent,
}

/// Draw the strip. Clicking or dragging moves `scrolled`.
pub fn rail(
    ui: &Ui,
    id: Id,
    rect: Rect,
    scale: RailScale,
    marks: impl Iterator<Item = RailMark>,
    scrolled: &mut f64,
) {
    let RailScale {
        rows,
        view_height,
        content,
    } = scale;
    let p = palette(ui);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, p.surface);
    let edge = Stroke::new(1.0, p.line_soft);
    painter.vline(rect.left() + 0.5, rect.y_range(), edge);
    painter.vline(rect.right() - 0.5, rect.y_range(), edge);

    let response = ui
        .interact(rect, id, Sense::click_and_drag())
        .on_hover_text("Click to jump");
    if let Some(pointer) = response.interact_pointer_pos() {
        let share = ((pointer.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        *scrolled = f64::from(share) * content.height - f64::from(view_height) / 2.0;
        *scrolled = scrolled.clamp(0.0, (content.height - f64::from(view_height)).max(0.0));
    }

    // Marks of the same kind on the same pixel are drawn once.
    let mut last = [f32::NEG_INFINITY; ChangeKind::ALL.len()];
    let inner = rect.shrink2(eframe::egui::vec2(2.0, 3.0));
    for mark in marks {
        let share = mark.row as f32 / rows.max(1) as f32;
        let y = (inner.top() + share * inner.height()).floor();
        let seen = &mut last[mark.kind as usize];
        if *seen == y && !mark.is_selected {
            continue;
        }
        *seen = y;
        let (left, right) = match mark.kind {
            ChangeKind::Added => (inner.center().x, inner.right()),
            ChangeKind::Removed => (inner.left(), inner.center().x),
            _ => (inner.left(), inner.right()),
        };
        let height = if mark.is_selected { 4.0 } else { 2.0 };
        let shape = Rect::from_min_max(pos2(left, y), pos2(right, y + height));
        painter.rect_filled(shape, 0.0, p.kind(mark.kind));
    }

    if content.height > f64::from(view_height) {
        let scale = f64::from(rect.height()) / content.height;
        let top = rect.top() + (*scrolled * scale) as f32;
        let height = (f64::from(view_height) * scale).max(6.0) as f32;
        let window = Rect::from_min_max(pos2(rect.left(), top), pos2(rect.right(), top + height));
        painter.rect_filled(window, 0.0, p.text.gamma_multiply(0.10));
    }
}
