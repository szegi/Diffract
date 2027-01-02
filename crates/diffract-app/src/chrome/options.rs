//! The panel with the comparison options.

use eframe::egui::{ComboBox, Frame, Margin, Response, RichText, ScrollArea, Stroke, TextEdit, Ui};

use super::sort_rules;
use crate::app::Action;
use crate::model::{Indent, Model, OptionSettings};
use crate::theme::{bold_font, code_font, palette, SMALL_SIZE};
use crate::widgets::{link_button, small_note, switch, text_field};

const COLUMN_GAP: f32 = 28.0;

#[derive(Clone, Copy)]
enum Section {
    Structure,
    Values,
    IgnoredPaths,
    Layout,
}

impl Section {
    const ALL: [Section; 4] = [
        Section::Structure,
        Section::Values,
        Section::IgnoredPaths,
        Section::Layout,
    ];

    fn title(self) -> &'static str {
        match self {
            Section::Structure => "Structure",
            Section::Values => "Values",
            Section::IgnoredPaths => "Ignore paths",
            Section::Layout => "Input and layout",
        }
    }

    fn width(self) -> f32 {
        match self {
            Section::Structure | Section::Values => 290.0,
            Section::IgnoredPaths => 350.0,
            Section::Layout => 250.0,
        }
    }
}

/// How many of the sections fit side by side; at least one.
fn fitting(sections: &[Section], room: f32) -> usize {
    let mut right = -COLUMN_GAP;
    let fits = sections.iter().take_while(|section| {
        right += COLUMN_GAP + section.width();
        right <= room
    });
    fits.count().max(1)
}

pub fn show(ui: &mut Ui, model: &mut Model, actions: &mut Vec<Action>) {
    let p = palette(ui);
    let pattern_errors = model
        .session()
        .map_or_else(Default::default, |s| s.cmp.pattern_errors.clone());
    let selected = model.selected_change().map(|c| c.path().to_string());
    let selected = selected.filter(|path| !path.is_empty());
    let options = &mut model.settings.options;
    let frame = Frame::new()
        .fill(p.surface)
        .inner_margin(Margin::symmetric(16, 12));
    // The rest of the window, down to the filters of the list.
    const OTHERS: f32 = 310.0;
    let height = ui.ctx().content_rect().height();
    let most = (height * 0.6).min(height - OTHERS);
    let shown = frame.show(ui, |ui| {
        let area = ScrollArea::vertical()
            .max_height(most)
            .min_scrolled_height(most);
        area.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut rest = &Section::ALL[..];
            while !rest.is_empty() {
                let (row, below) = rest.split_at(fitting(rest, ui.available_width()));
                rest = below;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_GAP;
                    for section in row {
                        column(ui, section.width(), section.title(), |ui| match section {
                            Section::Structure => structure(ui, options, actions),
                            Section::Values => values(ui, options, actions),
                            Section::IgnoredPaths => {
                                let selected = selected.as_deref();
                                ignored_paths(ui, options, selected, &pattern_errors, actions);
                            }
                            Section::Layout => layout(ui, options, actions),
                        });
                    }
                });
                ui.add_space(14.0);
            }
            heading(ui, "Sorting");
            sort_rules::show(ui, options, actions);
        });
    });
    let edge = shown.response.rect;
    ui.painter().hline(
        edge.x_range(),
        edge.bottom() - 0.5,
        Stroke::new(1.0, p.line),
    );
}

fn heading(ui: &mut Ui, text: &str) {
    let color = palette(ui).muted;
    ui.label(RichText::new(text).font(bold_font(SMALL_SIZE)).color(color));
}

fn column(ui: &mut Ui, width: f32, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing = eframe::egui::vec2(6.0, 5.0);
        heading(ui, title);
        add(ui);
    });
}

fn toggle(ui: &mut Ui, on: &mut bool, label: &str, actions: &mut Vec<Action>) {
    let response = switch(ui, on, label);
    note_edit(&response, false, actions);
}

pub(super) fn note_edit(response: &Response, is_typing: bool, actions: &mut Vec<Action>) {
    if response.changed() {
        actions.push(Action::OptionsEdited { is_typing });
    }
}

fn structure(ui: &mut Ui, o: &mut OptionSettings, actions: &mut Vec<Action>) {
    let switches = [
        (&mut o.ignore_key_order, "Ignore property order"),
        (&mut o.sort_keys, "Sort properties alphabetically"),
        (&mut o.ignore_array_order, "Ignore array order"),
        (&mut o.detect_moves, "Show moved array items as moves"),
        (&mut o.detect_renames, "Show renamed properties as renames"),
    ];
    for (on, label) in switches {
        toggle(ui, on, label, actions);
    }
    let label = ui.label("Match array items by property");
    let field = text_field(&mut o.array_match_key, "e.g. id").desired_width(f32::INFINITY);
    note_edit(&ui.add(field).labelled_by(label.id), true, actions);
    let note = "Objects with the same value are paired wherever they sit.";
    small_note(ui, note);
}

fn values(ui: &mut Ui, o: &mut OptionSettings, actions: &mut Vec<Action>) {
    let switches = [
        (&mut o.ignore_case, "Ignore letter case in strings"),
        (&mut o.trim_strings, "Ignore leading and trailing spaces"),
        (
            &mut o.null_equals_missing,
            "Treat null as a missing property",
        ),
        (
            &mut o.ignore_invisible,
            "Ignore invisible characters and accent encoding",
        ),
        (
            &mut o.decode_strings,
            "Compare JSON, JWT and base64 inside strings",
        ),
    ];
    for (on, label) in switches {
        toggle(ui, on, label, actions);
    }
    let label = ui.label("Number tolerance");
    let field = text_field(&mut o.number_tolerance, "0").desired_width(f32::INFINITY);
    note_edit(&ui.add(field).labelled_by(label.id), true, actions);
    small_note(ui, "Numbers no further apart than this are equal.");
}

fn ignored_paths(
    ui: &mut Ui,
    o: &mut OptionSettings,
    selected: Option<&str>,
    errors: &[String],
    actions: &mut Vec<Action>,
) {
    let p = palette(ui);
    let examples = ["**.timestamp", "metadata.id", "items[*].updatedAt"];
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(RichText::new("Add:").size(SMALL_SIZE).color(p.muted));
        for path in examples.into_iter().chain(selected) {
            let text = RichText::new(path).font(code_font(11.5));
            let button = ui.small_button(text);
            let button = if selected == Some(path) {
                button.on_hover_text("Ignore the selected difference's path")
            } else {
                button
            };
            if button.clicked() {
                o.ignore_path(path);
                actions.push(Action::OptionsEdited { is_typing: false });
            }
        }
    });
    let field = TextEdit::multiline(&mut o.ignore_paths)
        .font(code_font(SMALL_SIZE))
        .hint_text("metadata.id\nitems[*].updatedAt\n**.timestamp")
        .desired_rows(5)
        .desired_width(f32::INFINITY);
    note_edit(&ui.add(field), true, actions);
    small_note(ui, "One per line. [*] matches any index, * any property, ** any depth. JSON Pointers like /a/0/b work too.");
    if !errors.is_empty() {
        let text = format!("Not understood: {}", errors.join("; "));
        ui.label(RichText::new(text).size(SMALL_SIZE).color(p.rem));
    }
}

fn layout(ui: &mut Ui, o: &mut OptionSettings, actions: &mut Vec<Action>) {
    let lenient = "Allow comments and trailing commas";
    toggle(ui, &mut o.lenient, lenient, actions);
    ui.horizontal(|ui| {
        ui.label("Indentation");
        ComboBox::from_id_salt("indent")
            .selected_text(o.indent.label())
            .show_ui(ui, |ui| {
                for indent in Indent::ALL {
                    let choice = ui.selectable_value(&mut o.indent, indent, indent.label());
                    note_edit(&choice, false, actions);
                }
            })
            .response
            .accessible_name("Indentation");
    });
    if link_button(ui, "Restore defaults").clicked() {
        actions.push(Action::RestoreDefaults);
    }
}
