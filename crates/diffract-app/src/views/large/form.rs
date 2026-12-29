//! Choosing the files, starting, and progress.

use std::time::{Duration, Instant};

use diffract_core::huge::{Phase, Progress};
use diffract_core::Side;
use eframe::egui::{
    vec2, Align, Color32, Frame, Layout, Margin, ProgressBar, RichText, Stroke, Ui,
};

use super::{FileChoice, LargeView, Run};
use crate::app::{Action, LargeAction};
use crate::format::{bytes, count};
use crate::model::Model;
use crate::theme::{bold_font, palette, SMALL_SIZE, UI_SIZE};
use crate::widgets::{button, primary_button, side_dot, small_note, text_field};

impl LargeView {
    pub(super) fn show_files(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        ui.columns(2, |columns| {
            for (ui, side) in columns.iter_mut().zip(Side::BOTH) {
                show_file(ui, side, &mut self.files[side], actions);
            }
        });
    }

    pub(super) fn show_controls(
        &mut self,
        ui: &mut Ui,
        model: &mut Model,
        actions: &mut Vec<Action>,
    ) {
        let mut push = |action| actions.push(Action::Large(action));
        ui.horizontal(|ui| {
            let label = ui.label("Match records by");
            let key = text_field(
                &mut model.settings.record_key,
                "id, or a nested field like user.id",
            );
            ui.add(key.desired_width(260.0)).labelled_by(label.id);
            let is_running = matches!(self.run, Run::Running { .. });
            ui.add_enabled_ui(!is_running, |ui| {
                if primary_button(ui, "Compare files").clicked() {
                    push(LargeAction::Start);
                }
            });
            if is_running && button(ui, "Cancel").clicked() {
                push(LargeAction::Cancel);
            }
            if self.outcome().is_some() && button(ui, "Save full report…").clicked() {
                push(LargeAction::SaveReport);
            }
        });
        small_note(ui, "Reads NDJSON (one JSON value per line) or a file holding one big JSON array, of any size. The files stay on disk: only the records that differ are read back and compared field by field. Leave the field empty to compare records by position. The comparison options (ignored paths, letter case, number tolerance, sort rules, decoding) apply to every record.");
    }
}

fn show_file(ui: &mut Ui, side: Side, file: &mut FileChoice, actions: &mut Vec<Action>) {
    let p = palette(ui);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            side_dot(ui, side);
            let label = format!("{} file", side.name());
            ui.label(RichText::new(label).size(SMALL_SIZE).color(p.muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "Choose…").clicked() {
                    actions.push(Action::Large(LargeAction::PickFile(side)));
                }
                let has_file = matches!(file.info, Some(Ok(_)));
                let view = ui.add_enabled_ui(has_file, |ui| button(ui, "View"));
                let view = view.inner.on_hover_text("Read and search the file");
                if view.clicked() {
                    actions.push(Action::Large(LargeAction::View(side)));
                }
            });
        });
        let (name, color) = match &file.info {
            None => ("No file chosen".to_string(), p.faint),
            Some(Err(error)) => (error.clone(), p.rem),
            Some(Ok(info)) => (format!("{}  ({})", info.name, bytes(info.size)), p.text),
        };
        ui.label(RichText::new(name).font(bold_font(UI_SIZE)).color(color));
        let example = match side {
            Side::Left => r"Full path, e.g. C:\data\export-old.ndjson",
            Side::Right => r"Full path, e.g. C:\data\export-new.ndjson",
        };
        let field = text_field(&mut file.typed, example).desired_width(f32::INFINITY);
        if ui.add(field).lost_focus() {
            file.check();
        }
    });
}

pub(super) fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette(ui);
    let frame = Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(14, 12));
    frame.show(ui, add).inner
}

pub(super) fn show_progress(ui: &mut Ui, progress: &Progress, started: Instant) {
    // The job repaints only when it ends.
    ui.ctx().request_repaint_after(Duration::from_millis(200));
    let p = palette(ui);
    card(ui, |ui| {
        for side in Side::BOTH {
            let file = &progress.files[side];
            let (read, total) = (file.bytes_read(), file.bytes());
            ui.horizontal(|ui| {
                let label = |ui: &mut Ui| ui.label(side.name());
                ui.allocate_ui_with_layout(
                    vec2(70.0, 18.0),
                    Layout::left_to_right(Align::Center),
                    label,
                );
                let share = read as f32 / total.max(1) as f32;
                let width = (ui.available_width() - 300.0).max(80.0);
                let bar = ProgressBar::new(share).desired_width(width);
                ui.add(bar.desired_height(8.0).fill(p.accent));
                let text = if total > 0 {
                    let records = count(file.records());
                    format!("{} of {}, {records} records", bytes(read), bytes(total))
                } else {
                    String::new()
                };
                ui.label(RichText::new(text).size(SMALL_SIZE).color(p.muted));
            });
        }
        let seconds = started.elapsed().as_secs();
        let phase = match progress.phase() {
            Phase::Indexing => format!("Reading and indexing both files… ({seconds} s)"),
            Phase::Comparing => format!(
                "Comparing records by key… {} keys matched so far ({seconds} s)",
                count(progress.keys_joined())
            ),
        };
        ui.label(RichText::new(phase).color(p.muted));
    });
}

pub(super) fn show_error(ui: &mut Ui, error: &str) {
    notice(ui, palette(ui).rem, error);
}

/// A coloured box with a message.
pub(super) fn notice(ui: &mut Ui, color: Color32, text: &str) {
    let p = palette(ui);
    Frame::new()
        .fill(p.tint(color))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).color(color));
        });
}
