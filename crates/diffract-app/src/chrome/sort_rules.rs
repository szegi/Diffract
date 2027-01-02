//! The table of sort rules in the options.

use eframe::egui::{vec2, ComboBox, Grid, RichText, TextEdit, Ui};

use super::options::note_edit;
use crate::app::Action;
use crate::model::{OptionSettings, RuleSortAs, RuleTarget, SortRuleSettings};
use crate::theme::{code_font, palette, SMALL_SIZE, TINY_SIZE};
use crate::widgets::{link_button, small_note, switch, text_field};

pub fn show(ui: &mut Ui, options: &mut OptionSettings, actions: &mut Vec<Action>) {
    small_note(ui, "Both documents are sorted the same way before they're compared, so lists in a different order line up. Use Sort under an editor to apply the rules to that document's text.");
    let mut removed = None;
    if !options.sort_rules.is_empty() {
        // What the other columns leave, shared by the two text fields.
        const OTHERS: f32 = 470.0;
        let field_width = ((ui.available_width() - OTHERS) / 2.0).clamp(170.0, 420.0);
        let grid = Grid::new("sort rules").num_columns(7).spacing([10.0, 6.0]);
        grid.show(ui, |ui| {
            let muted = palette(ui).muted;
            for title in ["", "Sort", "At path", "By field", "Compare as", "Order", ""] {
                ui.label(RichText::new(title).size(TINY_SIZE).color(muted));
            }
            ui.end_row();
            for (index, rule) in options.sort_rules.iter_mut().enumerate() {
                if show_rule(ui, index, rule, field_width, actions) {
                    removed = Some(index);
                }
                ui.end_row();
            }
        });
    }
    if let Some(index) = removed {
        options.sort_rules.remove(index);
        actions.push(Action::OptionsEdited { is_typing: false });
    }
    if link_button(ui, "Add a sort rule").clicked() {
        options.sort_rules.push(SortRuleSettings::default());
        actions.push(Action::OptionsEdited { is_typing: false });
    }
}

/// Returns whether the rule should be removed.
fn show_rule(
    ui: &mut Ui,
    index: usize,
    rule: &mut SortRuleSettings,
    field_width: f32,
    actions: &mut Vec<Action>,
) -> bool {
    let is_for_keys = rule.target == RuleTarget::Keys;
    let on = switch(ui, &mut rule.is_on, "").on_hover_text("Use this rule");
    note_edit(&on, false, actions);

    let targets = [
        (RuleTarget::Items, "Array items"),
        (RuleTarget::Keys, "Object properties"),
    ];
    if choose(ui, (index, "Sort"), &mut rule.target, &targets, actions) {
        rule.sort_as = RuleSortAs::Auto;
    }

    let hint = if is_for_keys {
        "customer, ** for all objects"
    } else {
        "items, orders[*].lines, ** for all"
    };
    // A grid offers each cell only the width it had before.
    let field = |ui: &mut Ui, text, hint| {
        let field: TextEdit = text_field(text, hint).font(code_font(SMALL_SIZE));
        let size = vec2(field_width, ui.spacing().interact_size.y);
        ui.add_sized(size, field)
    };
    note_edit(&field(ui, &mut rule.path, hint), true, actions);
    if is_for_keys {
        ui.label("");
    } else {
        let hint = "name, user.name; empty = the items";
        note_edit(&field(ui, &mut rule.field, hint), true, actions);
    }

    let as_keys = [(RuleSortAs::Auto, "Name"), (RuleSortAs::Number, "Number")];
    let as_items = [
        (RuleSortAs::Auto, "Auto"),
        (RuleSortAs::Text, "Text"),
        (RuleSortAs::Number, "Number"),
        (RuleSortAs::Date, "Date"),
    ];
    let (sort_as, orders) = if is_for_keys {
        (&as_keys[..], [(false, "A to Z"), (true, "Z to A")])
    } else {
        (&as_items[..], [(false, "Ascending"), (true, "Descending")])
    };
    choose(
        ui,
        (index, "Compare as"),
        &mut rule.sort_as,
        sort_as,
        actions,
    );
    choose(ui, (index, "Order"), &mut rule.descending, &orders, actions);
    let remove = ui.small_button("×").on_hover_text("Remove this rule");
    remove.accessible_name("Remove rule").clicked()
}

/// A drop-down list. Returns whether the choice changed.
fn choose<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: (usize, &str),
    current: &mut T,
    choices: &[(T, &str)],
    actions: &mut Vec<Action>,
) -> bool {
    let before = *current;
    let label = choices.iter().find(|(value, _)| *value == before);
    ComboBox::from_id_salt(id)
        .selected_text(label.map_or("", |(_, label)| label))
        .show_ui(ui, |ui| {
            for (value, label) in choices {
                ui.selectable_value(current, *value, *label);
            }
        })
        .response
        .accessible_name(id.1);
    let has_changed = *current != before;
    if has_changed {
        actions.push(Action::OptionsEdited { is_typing: false });
    }
    has_changed
}
