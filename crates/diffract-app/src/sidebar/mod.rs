//! The list of differences and the details of the selected one.

mod detail;
mod list;

use diffract_core::{ChangeKind, Session, Side};
use eframe::egui::{vec2, Align, FontId, Layout, Margin, RichText, Ui};

use crate::app::Action;
use crate::format::{count, counted};
use crate::model::labels::{describe_error, kind_label};
use crate::model::{ListMode, Model};
use crate::theme::{bold_font, palette, ui_font, SMALL_SIZE};
use crate::widgets::{button, chip, mini_button, primary_button, tabs, text_field, Scroll};

#[derive(Default)]
pub struct Sidebar {
    scroll: Scroll,
    /// A difference whose row should be in view.
    reveal: Option<usize>,
    /// The height the list had when it was last scrolled to `reveal`. The
    /// details beside it take a few frames to find their size.
    revealed_at: Option<f32>,
    /// Where the list was drawn.
    #[cfg(test)]
    area: Option<eframe::egui::Rect>,
}

/// The order of the filter buttons.
const KINDS: [ChangeKind; 6] = [
    ChangeKind::Added,
    ChangeKind::Removed,
    ChangeKind::Modified,
    ChangeKind::Moved,
    ChangeKind::Renamed,
    ChangeKind::Reordered,
];

impl Sidebar {
    pub fn reveal(&mut self, change: usize) {
        self.reveal = Some(change);
        self.revealed_at = None;
    }

    /// Differences have other numbers in a new comparison.
    pub fn forget_changes(&mut self) {
        self.reveal = None;
    }

    pub fn show(&mut self, ui: &mut Ui, model: &mut Model, actions: &mut Vec<Action>) {
        let p = palette(ui);
        let area = ui.available_rect_before_wrap();
        ui.painter().rect_filled(area, 0.0, p.surface);
        ui.spacing_mut().item_spacing.y = 0.0;
        let frame = eframe::egui::Frame::new().inner_margin(Margin::symmetric(12, 10));
        frame.show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 8.0);
            show_verdict(ui, model);
            show_chips(ui, model, actions);
            let search = text_field(&mut model.changes.query, "Filter by path or value");
            let search = ui.add(search.desired_width(f32::INFINITY));
            if search.changed() {
                actions.push(Action::ListChanged);
            }
            show_stepper(ui, model, actions);
        });
        let has_list = model.session().is_some_and(|s| s.counts.total() > 0);
        let is_list_empty = has_list && model.changes.visible().is_empty();
        if model.selected_change().is_some() && !is_list_empty {
            detail::show(ui, model, actions);
        }
        if is_list_empty {
            show_no_match(ui, model, actions);
        } else if has_list {
            self.show_list(ui, model, actions);
        } else {
            show_note(ui, model, actions);
        }
    }
}

fn show_verdict(ui: &mut Ui, model: &Model) {
    let p = palette(ui);
    let quiet = |text: String| RichText::new(text).size(SMALL_SIZE).color(p.muted);
    let title = |text: String| RichText::new(text).font(bold_font(15.0));
    ui.horizontal(|ui| {
        let Some(session) = model.session() else {
            ui.label(quiet("Waiting for two valid documents".into()));
            return;
        };
        let total = session.counts.total();
        let is_filtered = session.cmp.filtering;
        if total == 0 && !is_filtered {
            ui.label(title("Identical".into()).color(p.add));
            return;
        }
        ui.label(title(match total {
            0 => "No differences".into(),
            n => counted(n, "difference", "differences"),
        }));
        if is_filtered {
            let hidden = match session.hidden_count() {
                0 => String::new(),
                n => format!(", {} hidden", count(n)),
            };
            ui.label(quiet(format!("in matching fields{hidden}")));
        }
    });
}

fn show_chips(ui: &mut Ui, model: &mut Model, actions: &mut Vec<Action>) {
    let p = palette(ui);
    let counts = model.session().map(|s| s.counts).unwrap_or_default();
    let compares_order = !model.settings.options.ignore_key_order;
    let current = model.changes.kind;
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        let all = count(counts.total());
        if chip(ui, &all, "All", p.text, current.is_none()).clicked() {
            picked = Some(None);
        }
        for kind in KINDS {
            let n = counts.get(kind);
            let is_offered = match kind {
                ChangeKind::Moved | ChangeKind::Renamed => n > 0,
                ChangeKind::Reordered => n > 0 || compares_order,
                _ => true,
            };
            let is_current = current == Some(kind);
            if is_offered
                && chip(ui, &count(n), kind_label(kind), p.kind(kind), is_current).clicked()
            {
                picked = Some((!is_current).then_some(kind));
            }
        }
    });
    if let Some(kind) = picked {
        model.changes.kind = kind;
        actions.push(Action::ListChanged);
    }
}

fn show_stepper(ui: &mut Ui, model: &mut Model, actions: &mut Vec<Action>) {
    // Long numbers need a line of their own.
    let is_long = model.changes.visible().len() >= 10_000;
    ui.horizontal(|ui| {
        let modes = [
            (
                ListMode::Grouped,
                "Grouped",
                "Group differences that repeat across array items",
            ),
            (ListMode::All, "All", "Every difference on its own line"),
        ];
        let font: FontId = ui_font(SMALL_SIZE);
        if let Some(mode) = tabs(ui, &modes, model.settings.list_mode, font) {
            model.settings.list_mode = mode;
            actions.push(Action::ListChanged);
        }
        if !is_long {
            show_steps(ui, model, actions);
        }
    });
    if is_long {
        ui.horizontal(|ui| show_steps(ui, model, actions));
    }
}

/// Buttons to go through the differences, and how far one has come.
fn show_steps(ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
    let visible = model.changes.visible().len();
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add_enabled_ui(visible > 0, |ui| {
            let next = mini_button(ui, "Next").on_hover_text("Next difference (F7)");
            if next.clicked() {
                actions.push(Action::Step(1));
            }
        });
        let at = match model.changes.selected_position() {
            Some(at) => count(at + 1),
            None if visible > 0 => "–".into(),
            None => "0".into(),
        };
        let text = format!("{at} of {}", count(visible));
        ui.label(RichText::new(text).size(SMALL_SIZE));
        ui.add_enabled_ui(visible > 0, |ui| {
            let previous = mini_button(ui, "Previous");
            let hint = "Previous difference (Shift+F7)";
            if previous.on_hover_text(hint).clicked() {
                actions.push(Action::Step(-1));
            }
        });
    });
}

/// What to say when there is nothing to list.
fn show_note(ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
    let Some(comparison) = &model.comparison else {
        return;
    };
    let frame = eframe::egui::Frame::new().inner_margin(Margin::symmetric(14, 12));
    frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        if let Some(session) = comparison.session() {
            let (title, text) = nothing_found(session, model);
            write_note(ui, title, &text);
            return;
        }
        if let Some(progress) = model.progress() {
            write_note(ui, progress, "");
            return;
        }
        let bad = Side::BOTH.into_iter().find(|s| comparison.error(*s).is_some());
        if let Some((side, error)) = bad.and_then(|s| Some((s, comparison.error(s)?))) {
            let title = format!("{} isn't valid JSON", side.name());
            write_note(ui, &title, "Fix it to see the differences.");
            let rem = palette(ui).rem;
            ui.label(RichText::new(describe_error(error)).color(rem));
            if button(ui, "Show the error").clicked() {
                actions.push(Action::GoToError(side));
            }
            return;
        }
        let empty = Side::BOTH.into_iter().filter(|s| comparison.is_empty(*s));
        match empty.collect::<Vec<_>>()[..] {
            [side] => {
                let name = side.name();
                let text = format!(
                    "Paste JSON into the {name} pane, drop a file onto it, or use Open."
                );
                write_note(ui, &format!("Add the {name} document"), &text);
            }
            _ => {
                let text = "Paste or drop a JSON document on each side. Differences appear here as you type.";
                write_note(ui, "Nothing to compare yet", text);
                if primary_button(ui, "Load the sample").clicked() {
                    actions.push(Action::LoadSample);
                }
            }
        }
    });
}

/// The list's own filters leave nothing.
fn show_no_match(ui: &mut Ui, model: &mut Model, actions: &mut Vec<Action>) {
    let frame = eframe::egui::Frame::new().inner_margin(Margin::symmetric(14, 12));
    frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let query = model.changes.query.trim();
        let kind = model.changes.kind.map(kind_label);
        let text = match (query, kind) {
            ("", kind) => format!("None is of the kind “{}”.", kind.unwrap_or("All")),
            (query, None) => format!("None has “{query}” in its path or value."),
            (query, Some(kind)) => {
                format!("None of the kind “{kind}” has “{query}” in its path or value.")
            }
        };
        write_note(ui, "No differences match", &text);
        if button(ui, "Show all differences").clicked() {
            model.changes.query.clear();
            model.changes.kind = None;
            actions.push(Action::ListChanged);
        }
    });
}

fn write_note(ui: &mut Ui, title: &str, text: &str) {
    let muted = palette(ui).muted;
    ui.label(RichText::new(title).font(bold_font(13.5)));
    if !text.is_empty() {
        ui.label(RichText::new(text).color(muted));
    }
}

fn nothing_found(session: &Session, model: &Model) -> (&'static str, String) {
    if !session.cmp.filtering {
        let text = "The documents are equivalent with the current options.";
        ("No differences", text.into())
    } else if session.cmp.matches > 0 {
        let hidden = counted(
            session.hidden_count(),
            "other difference is",
            "other differences are",
        );
        let text = format!("{hidden} hidden by the field filter.");
        ("No differences in the matching fields", text)
    } else {
        let what = model.settings.filter_mode.noun();
        let filter = model.filter_query.trim();
        let text = format!("Neither document has a {what} containing “{filter}”.");
        ("No fields match", text)
    }
}
