//! What the diff and table views say when there is nothing to show.

use diffract_core::Side;
use eframe::egui::Ui;

use super::edit::describe_error;
use crate::app::Action;
use crate::model::{FilterMode, Model, View};
use crate::widgets::placeholder;

/// Returns whether there is something to show after all.
pub fn show_if_empty(ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) -> bool {
    let Some(comparison) = &model.comparison else {
        return true;
    };
    let mut show = |title: &str, text: &str, buttons: &[(&str, Action)]| {
        let labels: Vec<&str> = buttons.iter().map(|(label, _)| *label).collect();
        if let Some(index) = placeholder(ui, title, text, &labels) {
            actions.push(buttons[index].1.clone());
        }
    };
    let edit = ("Open the editor", Action::SetView(View::Edit));
    if let Some(session) = comparison.session() {
        let is_diff = model.settings.view != View::Table;
        if !session.cmp.filtering || !session.cmp.rows.is_empty() || !is_diff {
            return false;
        }
        let what = match model.settings.filter_mode {
            FilterMode::Both => "property name or value",
            FilterMode::Keys => "property name",
            FilterMode::Values => "value",
        };
        show(
            &format!("No fields match “{}”", model.filter_query.trim()),
            &format!("Neither document has a {what} containing this text."),
            &[("Clear the filter", Action::ClearFilter)],
        );
        return true;
    }
    for side in Side::BOTH {
        if let Some(error) = comparison.error(side) {
            show(
                &format!("{} isn't valid JSON", side.name()),
                &describe_error(error),
                &[("Show the error", Action::GoToError(side))],
            );
            return true;
        }
    }
    let empty = Side::BOTH.into_iter().filter(|s| comparison.is_empty(*s));
    match empty.collect::<Vec<_>>()[..] {
        [side] => show(
            &format!("Add the {} document", side.name()),
            "The diff appears as soon as both sides hold valid JSON.",
            &[edit],
        ),
        _ => show(
            "Nothing to compare yet",
            "Paste or drop a JSON document on each side of the editor, or start with the sample.",
            &[("Load the sample", Action::LoadSample), edit],
        ),
    }
    true
}
