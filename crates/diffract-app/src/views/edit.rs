//! Both documents as editable text.

use diffract_core::{Side, Sides};
use eframe::egui::{pos2, vec2, Align, Color32, Id, Layout, Rect, RichText, Stroke, Ui, UiBuilder};

use crate::app::{Action, DocumentAction};
use crate::editor::{Beyond, EditorLook};
use crate::model::{Comparison, Document, Model};
use crate::theme::{bold_font, palette, SMALL_SIZE, UI_SIZE};
use crate::widgets::{mini_button, side_dot};

const HEAD: f32 = 34.0;
const FOOT: f32 = 36.0;
const ERROR: f32 = 34.0;
const GAP: f32 = 1.0;

pub fn editor_id(side: Side) -> Id {
    Id::unique(("editor", side))
}

pub fn show(ui: &mut Ui, model: &mut Model, actions: &mut Vec<Action>) {
    let area = ui.available_rect_before_wrap();
    ui.advance_cursor_after_rect(area);
    let middle = area.center().x.round();
    ui.painter()
        .vline(middle, area.y_range(), Stroke::new(1.0, palette(ui).line));
    let halves = Sides::new(
        Rect::from_min_max(area.min, pos2(middle - GAP, area.bottom())),
        Rect::from_min_max(pos2(middle + GAP, area.top()), area.max),
    );
    let comparison = model.comparison.clone();
    let indent = model.settings.options.indent.unit();
    for side in Side::BOTH {
        show_document(
            ui,
            halves[side],
            side,
            &mut model.documents[side],
            comparison.as_deref(),
            indent,
            actions,
        );
    }
}

fn show_document(
    ui: &mut Ui,
    rect: Rect,
    side: Side,
    document: &mut Document,
    comparison: Option<&Comparison>,
    indent: &str,
    actions: &mut Vec<Action>,
) {
    let error = comparison.and_then(|c| c.error(side));
    let (head, rest) = rect.split_top_bottom_at_y(rect.top() + HEAD);
    let (rest, foot) = rest.split_top_bottom_at_y(rect.bottom() - FOOT);
    let error_height = if error.is_some() { ERROR } else { 0.0 };
    let (body, error_bar) = rest.split_top_bottom_at_y(rest.bottom() - error_height);

    row(ui, head, (side, "head"), |ui| {
        show_heading(ui, side, document, comparison);
    });
    let no_marks = Default::default();
    let response = document.editor.show(
        ui,
        body,
        &EditorLook {
            id: editor_id(side),
            label: side.name(),
            marks: comparison.map_or(&no_marks, |c| &c.marks[side]),
            error_line: error.map(|e| e.line as usize),
            indent,
            placeholder: "Paste JSON, drop a file here, or press Open",
        },
    );
    if response.changed() {
        actions.push(Action::Document(side, DocumentAction::Edited));
    }
    // Before its first edit, a document may have taken another one's place.
    actions.extend(document.editor.take_beyond().map(|beyond| match beyond {
        Beyond::Undo => Action::Undo(Some(side)),
        Beyond::Redo => Action::Redo(Some(side)),
    }));
    if let Some(error) = error {
        let p = palette(ui);
        ui.painter().rect_filled(error_bar, 0.0, p.tint(p.rem));
        row(ui, error_bar, (side, "error"), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if mini_button(ui, "Go to error").clicked() {
                    actions.push(Action::GoToError(side));
                }
                let text = describe_error(error);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(eframe::egui::Label::new(RichText::new(text).color(p.rem)).truncate());
                });
            });
        });
    }
    let p = palette(ui);
    ui.painter().rect_filled(foot, 0.0, p.surface);
    ui.painter()
        .hline(foot.x_range(), foot.top(), Stroke::new(1.0, p.line_soft));
    row(ui, foot, (side, "foot"), |ui| {
        show_buttons(ui, side, actions)
    });
}

pub fn describe_error(error: &diffract_core::ParseError) -> String {
    format!(
        "Line {}, column {}: {}",
        error.line, error.column, error.message
    )
}

fn row(ui: &mut Ui, rect: Rect, salt: (Side, &str), add: impl FnOnce(&mut Ui)) {
    let builder = UiBuilder::new()
        .id_salt(salt)
        .max_rect(rect.shrink2(vec2(10.0, 0.0)))
        .layout(Layout::left_to_right(Align::Center));
    let mut ui = ui.new_child(builder);
    ui.set_clip_rect(rect.intersect(ui.clip_rect()));
    add(&mut ui);
}

fn show_heading(ui: &mut Ui, side: Side, document: &Document, comparison: Option<&Comparison>) {
    let p = palette(ui);
    let rect = ui.max_rect().expand2(vec2(10.0, 0.0));
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, p.surface);
    let edge = Stroke::new(1.0, p.line_soft);
    painter.hline(rect.x_range(), rect.bottom() - 0.5, edge);
    side_dot(ui, side);
    ui.label(RichText::new(side.name()).font(bold_font(UI_SIZE)));
    let (status, color) = status(ui, side, comparison);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(RichText::new(status).size(SMALL_SIZE).color(color));
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if let Some(source) = &document.source {
                let name = RichText::new(&source.name).color(p.muted);
                let label = ui.add(eframe::egui::Label::new(name).truncate());
                if let Some(path) = &source.path {
                    label.on_hover_text(path.display().to_string());
                }
            }
        });
    });
}

fn status(ui: &Ui, side: Side, comparison: Option<&Comparison>) -> (&'static str, Color32) {
    let p = palette(ui);
    match comparison {
        None => ("", p.muted),
        Some(c) if c.is_empty(side) => ("Empty", p.faint),
        Some(c) if c.error(side).is_some() => ("Invalid JSON", p.rem),
        Some(_) => ("Valid JSON", p.add),
    }
}

fn show_buttons(ui: &mut Ui, side: Side, actions: &mut Vec<Action>) {
    use DocumentAction::*;
    ui.spacing_mut().item_spacing.x = 2.0;
    let mut add = |ui: &mut Ui, label: &str, hint: &str, action: DocumentAction| {
        if mini_button(ui, label).on_hover_text(hint).clicked() {
            actions.push(Action::Document(side, action));
        }
    };
    add(ui, "Open", "Open a file (Ctrl+O)", Open);
    add(ui, "Paste", "Replace with clipboard text", Paste);
    add(ui, "Copy", "Copy text", Copy);
    add(ui, "Save", "Save to a file", Save);
    ui.add_space(4.0);
    let (line, _) = ui.allocate_exact_size(vec2(1.0, 16.0), eframe::egui::Sense::hover());
    ui.painter().rect_filled(line, 0.0, palette(ui).line);
    ui.add_space(4.0);
    let format_hint = "Pretty-print (Ctrl+Shift+F formats both)";
    add(ui, "Format", format_hint, Format);
    add(ui, "Minify", "Put on one line", Minify);
    let sort_hint = "Apply the sort rules from Options to this document";
    add(ui, "Sort", sort_hint, Sort);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        add(ui, "Clear", "Empty this document", Clear);
    });
}
