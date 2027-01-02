//! The selected difference in full.

use diffract_core::{Change, ChangeKind};
use eframe::egui::{
    Align, Color32, Frame, Label, Layout, Margin, RichText, ScrollArea, Sense, Stroke,
    TextWrapMode, Ui,
};

use super::list::delta_color;
use crate::app::Action;
use crate::code::{has_rtl, LineLook};
use crate::model::labels::{change_label, path_label, sort_suggestion};
use crate::model::{ChangeId, Model, View};
use crate::theme::{bold_font, code_font, palette, SMALL_SIZE, UI_SIZE};
use crate::widgets::{button, mini_button, small_note};

/// The largest share of the sidebar that details take.
const MOST: f32 = 0.55;

pub fn show(ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
    let (Some(change), Some(index)) = (model.selected_change(), model.changes.selected()) else {
        return;
    };
    let Some(id) = model.change_id(index) else {
        return;
    };
    let p = palette(ui);
    let most = ui.available_height() * MOST;
    let panel = eframe::egui::Panel::bottom("detail")
        .resizable(false)
        .show_separator_line(false)
        .max_size(most)
        .frame(
            Frame::new()
                .fill(p.surface)
                .inner_margin(Margin::symmetric(12, 10)),
        );
    let shown = panel.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
        show_head(ui, change, actions);
        let room = (most - 125.0).max(60.0);
        let body = ScrollArea::vertical().max_height(room);
        body.show(ui, |ui| show_body(ui, change, actions));
        show_actions(ui, change, id, model, actions);
    });
    let edge = shown.response.rect;
    ui.painter()
        .hline(edge.x_range(), edge.top() + 0.5, Stroke::new(1.0, p.line));
}

fn show_head(ui: &mut Ui, change: &Change, actions: &mut Vec<Action>) {
    let p = palette(ui);
    let color = if change.invisible.is_some() {
        p.accent
    } else {
        p.kind(change.kind)
    };
    ui.horizontal(|ui| {
        let kind = RichText::new(change_label(change)).font(bold_font(UI_SIZE));
        ui.label(kind.color(color));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if mini_button(ui, "Copy path").clicked() {
                actions.push(Action::Copy {
                    text: change.path().to_string(),
                    message: "Path copied".into(),
                });
            }
        });
    });
}

fn show_body(ui: &mut Ui, change: &Change, actions: &mut Vec<Action>) {
    let p = palette(ui);
    code_text(ui, path_label(change.path()), p.text);
    let place = |path: &Option<String>| path_label(path.as_deref().unwrap_or("")).to_string();
    let name = |key: &Option<String>| key.clone().unwrap_or_default();
    let is_elsewhere = change.left_path.is_some()
        && change.right_path.is_some()
        && change.left_path != change.right_path;
    match change.kind {
        ChangeKind::Moved => {
            let (from, to) = (place(&change.left_path), place(&change.right_path));
            let more = if change.value_changed {
                " and changed inside; the changes are listed separately"
            } else {
                ""
            };
            small_note(ui, &format!("Moved from {from} to {to}{more}"));
        }
        ChangeKind::Renamed => {
            let (from, to) = (name(&change.left_key), name(&change.right_key));
            let more = if change.value_changed {
                "and the value changed"
            } else {
                "same value"
            };
            small_note(ui, &format!("Renamed from {from} to {to}, {more}"));
        }
        _ if is_elsewhere => {
            let there = format!("In Modified: {}", place(&change.right_path));
            code_text(ui, &there, p.muted);
        }
        _ => {}
    }
    if let (true, Some(old), Some(new)) = (change.type_changed, change.left_type, change.right_type)
    {
        small_note(ui, &format!("{old} became {new}"));
    }
    if let Some(delta) = &change.delta {
        let text = RichText::new(delta).font(bold_font(UI_SIZE));
        ui.label(text.color(delta_color(p, delta)));
    }
    if let Some(notes) = &change.invisible {
        small_note(ui, "The values look the same but differ only by invisible characters or by how accented letters are encoded:");
        for note in notes {
            code_text(ui, &format!("• {note}"), p.text);
        }
    }
    let (left, right) = if change.kind == ChangeKind::Reordered {
        ("Original order", "Modified order")
    } else {
        ("Original", "Modified")
    };
    show_value(ui, left, change.left_value.as_deref(), p.rem, actions);
    show_value(ui, right, change.right_value.as_deref(), p.add, actions);
}

fn code_text(ui: &mut Ui, text: &str, color: Color32) {
    let text = RichText::new(text).font(code_font(SMALL_SIZE)).color(color);
    ui.add(Label::new(text).selectable(true));
}

fn show_value(
    ui: &mut Ui,
    label: &str,
    value: Option<&str>,
    color: Color32,
    actions: &mut Vec<Action>,
) {
    let Some(value) = value else {
        return;
    };
    let p = palette(ui);
    small_note(ui, label);
    let look = LineLook {
        palette: p,
        font: code_font(SMALL_SIZE),
        emphasis: None,
        needle: "",
        opacity: 1.0,
    };
    let mut job = look.job(value);
    job.wrap.max_width = ui.available_width() - 16.0;
    job.wrap.break_anywhere = true;
    let frame = Frame::new()
        .fill(p.tint(color))
        .corner_radius(7)
        .inner_margin(Margin::symmetric(8, 6));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !has_rtl(value) {
            ui.add(Label::new(job).selectable(true));
            return;
        }
        // Its words are in their order on screen, and would be copied so.
        let label = Label::new(job).selectable(false).sense(Sense::click());
        let label = ui.add(label).on_hover_text("Right-click to copy");
        label.context_menu(|ui| {
            if ui.button("Copy value").clicked() {
                actions.push(Action::Copy {
                    text: value.to_string(),
                    message: "Value copied".into(),
                });
            }
        });
    });
}

fn show_actions(
    ui: &mut Ui,
    change: &Change,
    id: ChangeId,
    model: &Model,
    actions: &mut Vec<Action>,
) {
    ui.horizontal_wrapped(|ui| {
        let path = change.path();
        if !path.is_empty() {
            let ignore =
                button(ui, "Ignore this path").on_hover_text("Add this path to Ignore paths");
            if ignore.clicked() {
                actions.push(Action::IgnorePath(path.to_string()));
            }
        }
        if let Some(rule) = sort_suggestion(change) {
            let label = if rule.field.is_empty() {
                "Sort this array".to_string()
            } else {
                format!("Sort this array by {}", rule.field)
            };
            let array = match rule.path.as_str() {
                "" => "the root array",
                path => path,
            };
            let hint = format!("Add a sort rule for {array}");
            if button(ui, &label).on_hover_text(hint).clicked() {
                actions.push(Action::SortArray(rule));
            }
        }
        if model.settings.view == View::Edit {
            if button(ui, "Show in diff").clicked() {
                actions.push(Action::ShowInDiff(id));
            }
        } else if button(ui, "Show in editors").clicked() {
            actions.push(Action::OpenInEditors(id));
        }
    });
}
