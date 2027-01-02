//! Replacing whole documents, and getting the old ones back.

use diffract_core::Side;
use eframe::egui::{Key, Modifiers};

use super::driver::{Driver, TestFolder};
use super::safety::{closes, saved, type_into};
use crate::app::closing::Closing;
use crate::app::files::{write_bytes, FileEvent, Saved};
use crate::app::{Action, DocumentAction};
use crate::model::View;

fn texts(driver: &mut Driver) -> (String, String) {
    let documents = &driver.app().model.documents;
    let text = |side: Side| documents[side].text().to_string();
    (text(Side::Left), text(Side::Right))
}

fn clear(side: Side) -> Action {
    Action::Document(side, DocumentAction::Clear)
}

fn pair(left: &str, right: &str) -> (String, String) {
    (left.into(), right.into())
}

#[test]
fn clearing_twice_keeps_what_was_typed() {
    let mut driver = Driver::new();
    type_into(&mut driver, Side::Left, "[1]");
    driver.act(clear(Side::Left));
    driver.act(clear(Side::Left));
    driver.click("Undo");
    assert_eq!(texts(&mut driver), pair("[1]", ""));
    assert!(driver.app().model.documents.left.is_unsaved());
}

#[test]
fn every_replacement_can_be_taken_back_in_turn() {
    let mut driver = Driver::new();
    type_into(&mut driver, Side::Left, "[1]");
    type_into(&mut driver, Side::Right, "[2]");
    driver.act(clear(Side::Left));
    driver.act(clear(Side::Right));
    driver.act(Action::LoadSample);
    assert_eq!(driver.app().model.settings.view, View::Split);
    driver.act(Action::Undo(None));
    assert_eq!(driver.app().model.settings.view, View::Edit);
    assert_eq!(texts(&mut driver), pair("", ""));
    driver.act(Action::Undo(None));
    assert_eq!(texts(&mut driver), pair("", "[2]"));
    driver.act(Action::Undo(None));
    assert_eq!(texts(&mut driver), pair("[1]", "[2]"));
    for _ in 0..2 {
        driver.act(Action::Redo(None));
    }
    assert_eq!(texts(&mut driver), pair("", ""));
}

#[test]
fn other_messages_leave_the_undo_button() {
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[2]");
    driver.act(clear(Side::Left));
    driver.act(Action::Document(Side::Right, DocumentAction::Copy));
    assert!(driver.shows("Copied Modified"));
    driver.shot("two-messages");
    driver.click("Undo");
    assert_eq!(texts(&mut driver), pair("[1]", "[2]"));
}

#[test]
fn the_undo_key_goes_on_past_the_first_edit() {
    let mut driver = Driver::new();
    driver.app().model.documents.left.editor.focus();
    driver.settle();
    driver.type_text("1");
    driver.act(clear(Side::Left));
    driver.type_text("2");
    assert!(!driver.shows("Undo"));
    let undo = |driver: &mut Driver| driver.press(Modifiers::COMMAND, Key::Z);
    let redo = |driver: &mut Driver| driver.press(Modifiers::COMMAND, Key::Y);
    for expected in ["", "1", "", ""] {
        undo(&mut driver);
        assert_eq!(texts(&mut driver).0, expected);
    }
    for expected in ["1", "", "2", "2"] {
        redo(&mut driver);
        assert_eq!(texts(&mut driver).0, expected);
    }
}

#[test]
fn the_undo_key_works_without_an_editor() {
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[2]");
    driver.set_view(View::Split);
    driver.act(Action::ClearBoth);
    driver.press(Modifiers::COMMAND, Key::Z);
    assert_eq!(texts(&mut driver), pair("[1]", "[2]"));
    driver.press(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(texts(&mut driver), pair("", ""));
}

#[test]
fn a_file_that_cannot_be_read_is_reported_with_the_other_one() {
    let folder = TestFolder::new("unreadable");
    let good = folder.write("good.json", "[1]");
    let bad = folder.path("bad.json");
    std::fs::write(&bad, b"{\"a\":\"\xE9\"}").unwrap();
    let mut driver = Driver::new();
    let ctx = driver.harness.ctx.clone();
    let event = |files| FileEvent::Dropped(Side::Left, files);
    driver.app().files.read(&ctx, vec![good, bad], event);
    driver.settle();
    assert!(driver.shows("Opened good.json"));
    assert!(driver.shows("Couldn't open bad.json"));
}

#[test]
fn saving_keeps_the_encoding_and_takes_the_new_name() {
    let folder = TestFolder::new("encoding");
    let old = folder.path("old.json");
    let bytes = b"\xFF\xFE[\0\r\0\n\x001\0]\0";
    std::fs::write(&old, bytes).unwrap();
    let mut driver = Driver::new();
    let ctx = driver.harness.ctx.clone();
    let event = |files| FileEvent::Dropped(Side::Left, files);
    driver.app().files.read(&ctx, vec![old], event);
    driver.settle();
    assert_eq!(texts(&mut driver).0, "[\n1]");

    let new = folder.path("new.json");
    let document = &mut driver.app().model.documents.left;
    write_bytes(&new, &document.to_bytes()).unwrap();
    assert_eq!(std::fs::read(&new).unwrap(), bytes);
    let state = document.editor.state();
    let done = Saved {
        message: "Original saved".into(),
        state: Some(state),
    };
    saved(&mut driver, FileEvent::Saved(done, new.clone()));
    let source = driver.app().model.documents.left.source.clone().unwrap();
    assert_eq!((source.name.as_str(), source.path), ("new.json", Some(new)));
}

#[test]
fn a_save_that_ends_after_a_replacement_still_counts() {
    let mut driver = Driver::new();
    let state = type_into(&mut driver, Side::Left, "[1]");
    driver.act(clear(Side::Left));
    let done = Saved {
        message: "Original saved".into(),
        state: Some(state),
    };
    saved(&mut driver, FileEvent::Saved(done, "a.json".into()));
    driver.act(Action::Undo(None));
    assert!(!driver.app().model.documents.left.is_unsaved());
}

#[test]
fn typing_after_it_was_decided_to_close_asks_again() {
    let mut driver = Driver::new();
    type_into(&mut driver, Side::Left, "[1]");
    // A slow export still holds the window open.
    driver.app().closing = Closing::Decided;
    type_into(&mut driver, Side::Left, "[2]");
    assert!(!closes(&mut driver, true));
    assert_eq!(driver.app().closing, Closing::Asking);
}

#[test]
fn going_to_an_error_survives_edits_and_selects_nothing() {
    let mut driver = Driver::new();
    driver.set_documents("{\"ż\" 1}", "{}");
    let editor = &mut driver.app().model.documents.left.editor;
    editor.focus();
    driver.harness.run_steps(2);
    driver
        .harness
        .event(eframe::egui::Event::Text("abc".into()));
    // Before the next comparison.
    let ctx = driver.harness.ctx.clone();
    let frame = eframe::Frame::_new_kittest();
    let app = driver.app();
    app.apply(&ctx, &frame, Action::GoToError(Side::Left));
    driver.settle();

    driver.set_documents("{\"ż\" 1}", "{}");
    driver.act(Action::GoToError(Side::Left));
    driver.type_text(":");
    assert_eq!(texts(&mut driver).0, "{\"ż\" :1}");
}
