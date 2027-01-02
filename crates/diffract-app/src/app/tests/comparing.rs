//! What happens while a comparison is on its way, and after it.

use diffract_core::Side;
use eframe::egui::Role;
use egui_kittest::kittest::Queryable;

use super::driver::Driver;
use crate::app::{Action, DocumentAction, Export};
use crate::editor::Rewrite;
use crate::model::View;

/// Carry out actions without a frame in between.
fn apply_all(driver: &mut Driver, actions: impl IntoIterator<Item = Action>) {
    let ctx = driver.harness.ctx.clone();
    let frame = eframe::Frame::_new_kittest();
    for action in actions {
        driver.app().apply(&ctx, &frame, action);
    }
}

#[test]
fn an_export_waits_for_the_comparison_of_what_is_there_now() {
    let mut driver = Driver::new();
    driver.set_documents(r#"{"a": 1, "b": 1}"#, r#"{"a": 2, "b": 1}"#);
    let editor = &mut driver.app().model.documents.right.editor;
    editor.rewrite(Rewrite::new(r#"{"a": 2, "b": 2}"#.into()));
    let edited = Action::Document(Side::Right, DocumentAction::Edited);
    apply_all(&mut driver, [edited, Action::Export(Export::CopyPaths)]);
    assert!(!driver.shows("copied"));
    driver.settle();
    assert!(driver.shows("2 paths copied"), "{:?}", driver.labels());
}

#[test]
fn a_filter_keeps_the_differences_and_an_edit_does_not() {
    let mut driver = Driver::new();
    driver.set_documents(r#"{"a": 1, "b": 1}"#, r#"{"a": 2, "b": 2}"#);
    driver.set_view(View::Split);
    let first = driver.app().model.comparison.clone().unwrap();
    driver.act(Action::Select(first.change_id(1)));

    driver.app().model.filter_query = "b".into();
    driver.act(Action::FilterEdited { is_typing: false });
    let filtered = driver.app().model.comparison.clone().unwrap();
    assert!(filtered.has_same_changes(&first));
    assert_eq!(filtered.session().unwrap().counts.total(), 1);
    assert_eq!(driver.app().model.changes.selected(), Some(1));

    let editor = &mut driver.app().model.documents.right.editor;
    editor.rewrite(Rewrite::new(r#"{"a": 1, "b": 2}"#.into()));
    driver.act(Action::Document(Side::Right, DocumentAction::Edited));
    let edited = driver.app().model.comparison.clone().unwrap();
    assert!(!edited.has_same_changes(&first));
    // The difference that an older comparison found means nothing now.
    driver.app().model.changes.select(None);
    driver.act(Action::Select(first.change_id(0)));
    assert_eq!(driver.app().model.changes.selected(), None);
}

#[test]
fn rewriting_tells_when_comments_are_gone() {
    let mut driver = Driver::new();
    driver.app().model.settings.options.lenient = true;
    driver.set_documents("[1, 2] // two", "[1]");
    driver.act(Action::Document(Side::Left, DocumentAction::Format));
    assert!(driver.shows("formatted without its comments"));
    let editor = &driver.app().model.documents.left.editor;
    assert!(!editor.text().contains("two"));
}

#[test]
fn lists_that_are_not_offered_are_counted() {
    let mut driver = Driver::new();
    let lists = |n: usize| {
        let list = |at: usize| format!(r#""list{at}": [{{"id": {n}}}]"#);
        let lists: Vec<String> = (0..510).map(list).collect();
        format!("{{{}}}", lists.join(","))
    };
    driver.set_documents(&lists(1), &lists(2));
    driver.set_view(View::Table);
    let list = driver
        .harness
        .get_by_role_and_label(Role::ComboBox, "Array");
    list.click();
    driver.settle();
    assert!(driver.shows("The largest 500 of 510 lists"));
}
