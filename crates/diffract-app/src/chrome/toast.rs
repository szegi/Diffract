//! Short messages at the bottom of the window.

use eframe::egui::{Align2, Area, Button, Context, Frame, Id, Label, Margin, Order, RichText};

use crate::app::Action;
use crate::theme::{bold_font, Palette, UI_SIZE};

#[derive(Default)]
pub struct Toasts {
    current: Option<Toast>,
}

struct Toast {
    text: String,
    has_undo: bool,
    /// When it disappears; set when it is first drawn.
    end: Option<f64>,
}

impl Toasts {
    pub fn show(&mut self, text: impl Into<String>) {
        self.set(text.into(), false);
    }

    /// A message with an Undo button.
    pub fn show_undoable(&mut self, text: impl Into<String>) {
        self.set(text.into(), true);
    }

    pub fn hide(&mut self) {
        self.current = None;
    }

    /// Take the message away if it offers an Undo that is no longer there.
    pub fn hide_undoable(&mut self) {
        self.current.take_if(|toast| toast.has_undo);
    }

    fn set(&mut self, text: String, has_undo: bool) {
        self.current = Some(Toast {
            text,
            has_undo,
            end: None,
        });
    }

    pub fn draw(&mut self, ctx: &Context, actions: &mut Vec<Action>) {
        let Some(toast) = &mut self.current else {
            return;
        };
        let now = ctx.input(|i| i.time);
        let end = *toast.end.get_or_insert(now + toast.seconds());
        if now >= end {
            self.current = None;
            return;
        }
        ctx.request_repaint_after_secs((end - now) as f32);
        let p = Palette::of_theme(ctx.theme());
        let area = Area::new(Id::unique("message"))
            .order(Order::Tooltip)
            .anchor(Align2::CENTER_BOTTOM, [0.0, -76.0]);
        let width = (ctx.content_rect().width() * 0.8).min(720.0);
        area.show(ctx, |ui| {
            let frame = Frame::new()
                .fill(p.text)
                .corner_radius(9)
                .inner_margin(Margin::symmetric(14, 8));
            frame.show(ui, |ui| {
                ui.set_max_width(width);
                ui.horizontal(|ui| {
                    let font = bold_font(UI_SIZE);
                    let text = RichText::new(&toast.text).font(font.clone()).color(p.bg);
                    ui.add(Label::new(text).wrap());
                    if toast.has_undo {
                        let undo = RichText::new("Undo").font(font).color(p.bg).underline();
                        let button = Button::new(undo).frame_when_inactive(false);
                        if ui.add(button).clicked() {
                            actions.push(Action::Undo);
                        }
                    }
                });
            });
        });
    }
}

impl Toast {
    fn seconds(&self) -> f64 {
        const LONG: usize = 60;
        match self.text.len() {
            _ if self.has_undo => 8.0,
            length if length > LONG => 5.0,
            _ => 2.2,
        }
    }
}
