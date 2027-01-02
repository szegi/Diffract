//! Short messages at the bottom of the window.

use eframe::egui::{Align2, Area, Button, Context, Frame, Id, Label, Margin, Order, RichText, Ui};

use crate::app::Action;
use crate::theme::{bold_font, Palette, UI_SIZE};

#[derive(Default)]
pub struct Toasts {
    message: Option<Toast>,
    /// A message with an Undo button. Other messages do not take it away.
    undoable: Option<Toast>,
}

struct Toast {
    text: String,
    has_undo: bool,
    seconds: f64,
    /// When it disappears; set when it is first drawn.
    end: Option<f64>,
}

impl Toasts {
    pub fn show(&mut self, text: impl Into<String>) {
        self.message = Some(Toast::new(text.into(), false));
    }

    /// A message about something that nobody expects.
    pub fn show_longer(&mut self, text: impl Into<String>) {
        let toast = Toast::new(text.into(), false);
        self.message = Some(Toast {
            seconds: 15.0,
            ..toast
        });
    }

    /// A message with an Undo button.
    pub fn show_undoable(&mut self, text: impl Into<String>) {
        self.message = None;
        self.undoable = Some(Toast::new(text.into(), true));
    }

    /// Take the message away that offers an Undo which is no longer there.
    pub fn hide_undoable(&mut self) {
        self.undoable = None;
    }

    pub fn draw(&mut self, ctx: &Context, actions: &mut Vec<Action>) {
        let now = ctx.input(|i| i.time);
        for toast in [&mut self.message, &mut self.undoable] {
            toast.take_if(|toast| toast.seconds_left(now) <= 0.0);
        }
        let toasts = [&self.message, &self.undoable].into_iter().flatten();
        if toasts.clone().next().is_none() {
            return;
        }
        let area = Area::new(Id::unique("message"))
            .order(Order::Tooltip)
            .anchor(Align2::CENTER_BOTTOM, [0.0, -76.0]);
        area.show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.vertical_centered(|ui| {
                for toast in toasts {
                    toast.draw(ui, actions);
                }
            });
        });
    }
}

impl Toast {
    fn new(text: String, has_undo: bool) -> Toast {
        const LONG: usize = 60;
        let seconds = match text.len() {
            _ if has_undo => 8.0,
            length if length > LONG => 5.0,
            _ => 2.2,
        };
        Toast {
            text,
            has_undo,
            seconds,
            end: None,
        }
    }

    fn seconds_left(&mut self, now: f64) -> f64 {
        *self.end.get_or_insert(now + self.seconds) - now
    }

    fn draw(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let ctx = ui.ctx().clone();
        if let Some(end) = self.end {
            let now = ctx.input(|i| i.time);
            ctx.request_repaint_after_secs((end - now) as f32);
        }
        let p = Palette::of_theme(ctx.theme());
        let frame = Frame::new()
            .fill(p.text)
            .corner_radius(9)
            .inner_margin(Margin::symmetric(14, 8));
        frame.show(ui, |ui| {
            ui.set_max_width((ctx.content_rect().width() * 0.8).min(720.0));
            ui.horizontal(|ui| {
                let font = bold_font(UI_SIZE);
                let text = RichText::new(&self.text).font(font.clone()).color(p.bg);
                ui.add(Label::new(text).wrap());
                if self.has_undo {
                    let undo = RichText::new("Undo").font(font).color(p.bg).underline();
                    let button = Button::new(undo).frame_when_inactive(false);
                    if ui.add(button).clicked() {
                        actions.push(Action::Undo(None));
                    }
                }
            });
        });
    }
}
