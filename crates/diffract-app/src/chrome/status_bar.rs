use diffract_core::Side;
use eframe::egui::{Align, Color32, Frame, Label, Layout, Margin, RichText, Ui};

use crate::format::{count, counted};
use crate::model::{FilterMode, Model, View, MOST_MARKS};
use crate::theme::{palette, SMALL_SIZE, TINY_SIZE};

pub fn show(ui: &mut Ui, model: &Model) {
    let p = palette(ui);
    let quiet = |text: String| RichText::new(text).size(SMALL_SIZE).color(p.muted);
    let frame = Frame::new()
        .fill(p.surface)
        .inner_margin(Margin::symmetric(12, 3));
    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.set_width(ui.available_width());
            for side in Side::BOTH {
                let lines = model.documents[side].editor.line_count();
                let lines = counted(lines, "line", "lines");
                ui.label(quiet(format!("{}: {lines}", side.name())));
                ui.add_space(8.0);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if let (Some(comparison), Some(_)) = (&model.comparison, model.session()) {
                    let ms = comparison.outcome().elapsed.as_millis();
                    ui.label(quiet(format!("Compared in {} ms", count(ms))));
                    ui.add_space(6.0);
                }
                if let Some(comparison) = &model.comparison {
                    let marks = &comparison.marks;
                    let is_cut = |side: Side| marks[side].len() >= MOST_MARKS;
                    let is_cut = Side::BOTH.into_iter().any(is_cut);
                    if is_cut && model.settings.view == View::Edit {
                        let lines = count(MOST_MARKS);
                        let text = format!("Only {lines} lines are marked");
                        flag(ui, &text, p.raised, p.muted);
                    }
                }
                for text in model.settings.options.describe().iter().rev() {
                    flag(ui, text, p.raised, p.muted);
                }
                if let Some(text) = describe_filter(model) {
                    flag(ui, &text, p.selected, p.accent);
                }
            });
        });
    });
}

/// A label on a coloured pill, left out when there is no room for it.
fn flag(ui: &mut Ui, text: &str, fill: Color32, color: Color32) {
    const LEAST: f32 = 60.0;
    if ui.available_width() < LEAST {
        return;
    }
    let frame = Frame::new()
        .fill(fill)
        .corner_radius(8)
        .inner_margin(Margin::symmetric(7, 1));
    frame.show(ui, |ui| {
        ui.add(Label::new(RichText::new(text).size(TINY_SIZE).color(color)).truncate());
    });
}

fn describe_filter(model: &Model) -> Option<String> {
    let query = model.filter_query.trim();
    let what = match model.settings.filter_mode {
        FilterMode::Both => "Fields",
        FilterMode::Keys => "Keys",
        FilterMode::Values => "Values",
    };
    (!query.is_empty()).then(|| format!("{what} matching “{query}”"))
}
