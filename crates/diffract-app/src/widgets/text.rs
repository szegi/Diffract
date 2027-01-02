//! Text that has to fit into a fixed space.

use std::sync::Arc;

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{pos2, Align2, Color32, FontId, Galley, Painter, Rect, TextFormat};

use crate::code::append_text;

/// One line, cut with "…" when it is too wide.
pub fn one_line(painter: &Painter, mut job: LayoutJob, width: f32) -> Arc<Galley> {
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    // Line breaks inside values would hide what follows them.
    if job.text.contains('\n') {
        job.text = job.text.replace('\n', " ");
    }
    painter.layout_job(job)
}

/// Draw one line at the left of `rect`, in its vertical middle. Returns
/// where the text ends.
pub fn paint_line(painter: &Painter, rect: Rect, job: LayoutJob) -> f32 {
    let galley = one_line(painter, job, rect.width());
    let at = pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
    let end = at.x + galley.size().x;
    painter.galley(at, galley, Color32::PLACEHOLDER);
    end
}

pub fn paint_text(painter: &Painter, rect: Rect, text: &str, font: FontId, color: Color32) -> f32 {
    paint_line(painter, rect, simple(text, font, color))
}

/// Draw a path, cutting its beginning when it is too long: the end says more.
pub fn paint_path(painter: &Painter, rect: Rect, path: &str, font: FontId, color: Color32) {
    let galley = painter.layout_job(simple(path, font.clone(), color));
    if galley.size().x <= rect.width() {
        painter.galley(
            pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        return;
    }
    let dots = painter.text(rect.left_center(), Align2::LEFT_CENTER, "…", font, color);
    let inside = Rect::from_min_max(pos2(dots.right(), rect.top()), rect.max);
    let painter = painter.with_clip_rect(inside.intersect(painter.clip_rect()));
    let at = pos2(
        rect.right() - galley.size().x,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(at, galley, color);
}

pub fn simple(text: &str, font: FontId, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    append_text(&mut job, text, &TextFormat::simple(font, color));
    job
}
