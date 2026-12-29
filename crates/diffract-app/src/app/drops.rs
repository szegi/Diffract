//! Files dropped onto the window.

use std::path::PathBuf;

use diffract_core::{Side, Sides};
use eframe::egui::{pos2, Align2, Context, Id, LayerId, Order, Pos2, Rect, Stroke, StrokeKind};
use eframe::Frame;

use super::files::FileEvent;
use super::App;
use crate::model::View;
use crate::theme::{bold_font, Palette};

impl App {
    /// `stage` is where the views are; its halves stand for the documents.
    pub(super) fn handle_drops(&mut self, ctx: &Context, frame: &Frame, stage: Rect) {
        let is_hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            let files = i.raw.dropped_files.iter();
            files.map(|file| file.path().to_path_buf()).collect()
        });
        if !is_hovering && dropped.is_empty() {
            return;
        }
        let side = match pointer_while_dragging(ctx, frame) {
            Some(pointer) if pointer.x < stage.center().x => Side::Left,
            Some(_) => Side::Right,
            None => self.next_side(),
        };
        let view = self.model.settings.view;
        if is_hovering {
            self.paint_targets(ctx, stage, side);
            // The window gets no pointer events during the drag.
            ctx.request_repaint();
        }
        if dropped.is_empty() {
            return;
        }
        match view {
            View::Many => self.files.read(ctx, dropped, FileEvent::Targets),
            View::Large if dropped.len() == 1 => self.large.set_file(side, &dropped[0]),
            View::Large => {
                for (side, path) in Side::BOTH.into_iter().zip(&dropped) {
                    self.large.set_file(side, path);
                }
            }
            _ => {
                let event = move |files| FileEvent::Dropped(side, files);
                let first_two = dropped.into_iter().take(2).collect();
                self.files.read(ctx, first_two, event);
            }
        }
    }

    /// The document to fill when the pointer's place is unknown.
    fn next_side(&self) -> Side {
        let documents = &self.model.documents;
        let blank = Side::BOTH.into_iter().find(|s| documents[*s].is_blank());
        blank.unwrap_or(self.focused_side)
    }

    fn paint_targets(&self, ctx: &Context, stage: Rect, over: Side) {
        let p = Palette::of_theme(ctx.theme());
        let layer = LayerId::new(Order::Foreground, Id::unique("drop targets"));
        let painter = ctx.layer_painter(layer);
        if self.model.settings.view == View::Many {
            painter.rect_filled(stage, 0.0, p.bg.gamma_multiply(0.85));
            let text = "Drop to add files to compare";
            let font = bold_font(17.0);
            painter.text(stage.center(), Align2::CENTER_CENTER, text, font, p.text);
            return;
        }
        let middle = stage.center().x;
        let halves = Sides::new(
            Rect::from_min_max(stage.min, pos2(middle, stage.bottom())),
            Rect::from_min_max(pos2(middle, stage.top()), stage.max),
        );
        for side in Side::BOTH {
            let half = halves[side].shrink(8.0);
            let is_over = side == over;
            let color = if is_over { p.accent } else { p.faint };
            painter.rect(
                half,
                12,
                p.bg.gamma_multiply(0.85),
                Stroke::new(if is_over { 2.0 } else { 1.0 }, color),
                StrokeKind::Inside,
            );
            let text = format!("Drop for {}", side.name());
            let font = bold_font(17.0);
            painter.text(half.center(), Align2::CENTER_CENTER, text, font, color);
        }
    }
}

/// Windows sends no pointer positions while files are dragged over the
/// window, so ask for it.
#[cfg(windows)]
fn pointer_while_dragging(ctx: &Context, frame: &Frame) -> Option<Pos2> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let corner = frame.winit_window()?.inner_position().ok()?;
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: `point` is a valid place to write the position to.
    let is_known = unsafe { GetCursorPos(&mut point) } != 0;
    let scale = ctx.pixels_per_point();
    is_known.then(|| {
        pos2(
            (point.x - corner.x) as f32 / scale,
            (point.y - corner.y) as f32 / scale,
        )
    })
}

#[cfg(not(windows))]
fn pointer_while_dragging(_ctx: &Context, _frame: &Frame) -> Option<Pos2> {
    None
}
