//! Closing the window without losing anything.

use diffract_core::Side;
use eframe::egui::{Context, ViewportCommand};
use eframe::Frame;

use super::{App, CloseChoice};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Closing {
    #[default]
    No,
    /// The question about unsaved changes is on screen.
    Asking,
    /// Every changed document is saved, one after the other.
    Saving,
    /// It is decided: close as soon as no file is being written.
    Decided,
}

impl App {
    /// Hold the window open while something would be lost.
    pub(super) fn handle_close(&mut self, ctx: &Context) {
        let is_requested = ctx.input(|i| i.viewport().close_requested());
        if is_requested && self.closing != Closing::Decided {
            self.closing = match self.next_unsaved() {
                Some(_) => Closing::Asking,
                None => Closing::Decided,
            };
        }
        let can_close = self.closing == Closing::Decided && !self.files.is_writing();
        if is_requested && !can_close {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        } else if can_close && !is_requested {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    pub(super) fn answer_closing(&mut self, ctx: &Context, frame: &Frame, choice: CloseChoice) {
        match choice {
            CloseChoice::Cancel => self.closing = Closing::No,
            CloseChoice::Discard => self.closing = Closing::Decided,
            CloseChoice::Save => {
                self.closing = Closing::Saving;
                self.save_next(ctx, frame);
            }
        }
    }

    /// A document was saved: go on with the other one, or close.
    pub(super) fn save_next(&mut self, ctx: &Context, frame: &Frame) {
        if self.closing != Closing::Saving {
            return;
        }
        match self.next_unsaved() {
            Some(side) => self.save_document(ctx, frame, side),
            None => {
                self.closing = Closing::Decided;
                ctx.request_repaint();
            }
        }
    }

    /// Something was not saved, so the window stays.
    pub(super) fn stop_closing(&mut self) {
        if self.closing != Closing::Asking {
            self.closing = Closing::No;
        }
    }

    fn next_unsaved(&self) -> Option<Side> {
        let documents = &self.model.documents;
        let mut sides = Side::BOTH.into_iter();
        sides.find(|side| documents[*side].is_unsaved())
    }
}
