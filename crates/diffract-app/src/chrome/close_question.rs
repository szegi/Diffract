use diffract_core::Side;
use eframe::egui::{Context, Frame, Id, Label, Margin, Modal, RichText};

use crate::app::{Action, CloseChoice};
use crate::model::Model;
use crate::theme::{bold_font, Palette, UI_SIZE};
use crate::widgets::{button, primary_button};

const WIDTH: f32 = 420.0;

/// Ask what to do with unsaved changes before the window closes.
pub fn show(ctx: &Context, model: &Model, actions: &mut Vec<Action>) {
    let p = Palette::of_theme(ctx.theme());
    let frame = Frame::new()
        .fill(p.surface)
        .stroke((1.0, p.line))
        .corner_radius(10)
        .inner_margin(Margin::same(18));
    let modal = Modal::new(Id::unique("close")).frame(frame);
    let mut choice = None;
    let shown = modal.show(ctx, |ui| {
        ui.set_width(WIDTH);
        ui.spacing_mut().item_spacing.y = 10.0;
        let title = "Save your changes before closing?";
        ui.label(RichText::new(title).font(bold_font(UI_SIZE + 2.0)));
        ui.add(Label::new(RichText::new(describe(model)).color(p.muted)).wrap());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let buttons = [
                (primary_button(ui, "Save…"), CloseChoice::Save),
                (button(ui, "Close without saving"), CloseChoice::Discard),
                (button(ui, "Cancel"), CloseChoice::Cancel),
            ];
            // The keyboard should not reach the editors behind.
            if !buttons.iter().any(|(button, _)| button.has_focus()) {
                buttons[0].0.request_focus();
            }
            let clicked = buttons.iter().find(|(button, _)| button.clicked());
            choice = clicked.map(|(_, choice)| *choice);
        });
    });
    if shown.should_close() {
        choice = Some(CloseChoice::Cancel);
    }
    actions.extend(choice.map(Action::Close));
}

fn describe(model: &Model) -> String {
    let unsaved = |side: Side| {
        let document = &model.documents[side];
        document.is_unsaved().then(|| match document.file_name() {
            Some(name) => format!("{} ({name})", side.name()),
            None => side.name().to_string(),
        })
    };
    let names: Vec<String> = Side::BOTH.into_iter().filter_map(unsaved).collect();
    let verb = if names.len() == 1 { "has" } else { "have" };
    format!(
        "{} {verb} changes that are not saved in a file.",
        names.join(" and ")
    )
}
