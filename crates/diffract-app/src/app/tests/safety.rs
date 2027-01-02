//! Closing, saving and rewriting without losing what somebody typed.

use std::time::Instant;

use diffract_core::Side;
use eframe::egui::{Key, Modifiers, ViewportCommand, ViewportEvent, ViewportId};

use super::driver::{Driver, TestFolder};
use crate::app::closing::Closing;
use crate::app::files::{write_text, FileEvent, Saved};
use crate::app::{Action, CloseChoice, DocumentAction};
use crate::editor::{Rewrite, TextState};

const QUESTION: &str = "Save your changes before closing?";

pub(super) fn type_into(driver: &mut Driver, side: Side, text: &str) -> TextState {
    let app = driver.app();
    app.model.documents[side]
        .editor
        .rewrite(Rewrite::new(text.into()));
    driver.act(Action::Document(side, DocumentAction::Edited));
    driver.app().model.documents[side].editor.state()
}

/// Send one frame's commands to the window, after pressing its close button
/// if `is_requested`. Returns whether the window closes.
pub(super) fn closes(driver: &mut Driver, is_requested: bool) -> bool {
    if is_requested {
        let viewports = &mut driver.harness.input_mut().viewports;
        let window = viewports.entry(ViewportId::ROOT).or_default();
        window.events.push(ViewportEvent::Close);
    }
    driver.harness.step();
    let viewports = &mut driver.harness.input_mut().viewports;
    viewports
        .entry(ViewportId::ROOT)
        .or_default()
        .events
        .clear();
    let output = &driver.harness.output().viewport_output;
    let commands = &output[&ViewportId::ROOT].commands;
    if is_requested {
        !commands.contains(&ViewportCommand::CancelClose)
    } else {
        commands.contains(&ViewportCommand::Close)
    }
}

pub(super) fn saved(driver: &mut Driver, event: FileEvent) {
    let ctx = driver.harness.ctx.clone();
    let frame = eframe::Frame::_new_kittest();
    driver.app().handle_file_event(&ctx, &frame, event);
}

#[test]
fn nothing_is_asked_without_changes() {
    let mut driver = Driver::new();
    assert!(closes(&mut driver, true));
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[2]");
    driver.act(Action::Swap);
    assert!(closes(&mut driver, true));
}

#[test]
fn closing_asks_about_changes() {
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[2]");
    type_into(&mut driver, Side::Right, "[3]");
    assert!(!closes(&mut driver, true));
    driver.settle();
    assert!(driver.shows(QUESTION));
    assert!(driver.shows("Modified (after.json) has changes"));
    driver.shot("close-question");
    driver.press(Modifiers::NONE, Key::Escape);
    assert!(!driver.shows(QUESTION));
    assert!(!closes(&mut driver, false));

    assert!(!closes(&mut driver, true));
    let ctx = driver.harness.ctx.clone();
    let frame = eframe::Frame::_new_kittest();
    let discard = Action::Close(CloseChoice::Discard);
    driver.app().apply(&ctx, &frame, discard);
    assert!(closes(&mut driver, false));
    assert!(closes(&mut driver, true));
}

#[test]
fn typing_does_not_reach_the_editor_behind_the_question() {
    let mut driver = Driver::new();
    driver.app().model.documents.left.editor.focus();
    driver.settle();
    driver.type_text("[1");
    assert!(!closes(&mut driver, true));
    driver.settle();
    driver.type_text("2");
    driver.press(Modifiers::COMMAND, Key::Num2);
    assert!(driver.shows(QUESTION));
    assert_eq!(driver.app().model.documents.left.text(), "[1");
    driver.click("Cancel");
    assert!(!driver.shows(QUESTION));
}

#[test]
fn the_window_closes_once_everything_is_saved() {
    let mut driver = Driver::new();
    let state = type_into(&mut driver, Side::Left, "[1]");
    let event = |state| {
        let saved = Saved {
            message: "Original saved".into(),
            state: Some(state),
        };
        FileEvent::Saved(saved, "new.json".into())
    };
    driver.app().closing = Closing::Saving;
    saved(&mut driver, FileEvent::SaveCancelled);
    assert_eq!(driver.app().closing, Closing::No);
    driver.app().closing = Closing::Saving;
    saved(&mut driver, FileEvent::Failed("The disk is full".into()));
    assert_eq!(driver.app().closing, Closing::No);
    assert!(driver.app().model.documents.left.is_unsaved());

    driver.app().closing = Closing::Saving;
    saved(&mut driver, event(state));
    assert!(closes(&mut driver, false));
}

#[test]
fn the_window_waits_for_a_file_that_is_written() {
    let mut driver = Driver::new();
    let ctx = driver.harness.ctx.clone();
    let writing = driver.app().files.hold(&ctx);
    assert!(!closes(&mut driver, true));
    assert!(!closes(&mut driver, false));
    assert!(!closes(&mut driver, true), "asking again does not help");
    drop(writing);
    driver.settle();
    assert!(closes(&mut driver, true));
}

#[test]
fn swapping_and_undo_keep_track_of_changes() {
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[2]");
    type_into(&mut driver, Side::Left, "[3]");
    driver.act(Action::Swap);
    let unsaved = |driver: &mut Driver| {
        let documents = &driver.app().model.documents;
        (documents.left.is_unsaved(), documents.right.is_unsaved())
    };
    assert_eq!(unsaved(&mut driver), (false, true));
    driver.act(Action::ClearBoth);
    assert_eq!(unsaved(&mut driver), (false, false));
    driver.act(Action::Undo(None));
    assert_eq!(unsaved(&mut driver), (false, true));
}

#[test]
fn swapping_can_be_taken_back() {
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[2]");
    let texts = |driver: &mut Driver| {
        let documents = &driver.app().model.documents;
        format!("{} {}", documents.left.text(), documents.right.text())
    };
    driver.act(Action::ClearBoth);
    driver.act(Action::Undo(None));
    driver.act(Action::Swap);
    assert_eq!(texts(&mut driver), "[2] [1]");
    driver.act(Action::Document(Side::Left, DocumentAction::Clear));
    driver.act(Action::Undo(Some(Side::Left)));
    assert_eq!(texts(&mut driver), "[2] [1]");
    driver.act(Action::Undo(Some(Side::Left)));
    assert_eq!(texts(&mut driver), "[1] [2]");
    driver.act(Action::Redo(Some(Side::Left)));
    assert_eq!(texts(&mut driver), "[2] [1]");
}

#[test]
fn rewriting_keeps_the_end_of_the_last_line() {
    let mut driver = Driver::new();
    driver.set_documents("[1, 2]\n", "[1, 2]");
    for side in Side::BOTH {
        driver.act(Action::Document(side, DocumentAction::Minify));
    }
    let documents = &driver.app().model.documents;
    assert_eq!(documents.left.text(), "[1,2]\n");
    assert_eq!(documents.right.text(), "[1,2]");
}

#[test]
fn a_document_that_changed_meanwhile_is_not_rewritten() {
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[2]");
    let ctx = driver.harness.ctx.clone();
    let frame = eframe::Frame::_new_kittest();
    let format = Action::Document(Side::Left, DocumentAction::Format);
    // Without a frame in between, so that the result is not taken in yet.
    driver.app().apply(&ctx, &frame, format.clone());
    let editor = &mut driver.app().model.documents.left.editor;
    editor.rewrite(Rewrite::new("[1,5]".into()));
    driver.settle();
    assert_eq!(driver.app().model.documents.left.text(), "[1,5]");
    assert!(driver.shows("Original changed in the meantime"));

    driver.app().apply(&ctx, &frame, format);
    driver.app().apply(&ctx, &frame, Action::Swap);
    driver.settle();
    let documents = &driver.app().model.documents;
    assert_eq!(documents.left.text(), "[2]");
    assert_eq!(documents.right.editor.line_count(), 4);
}

/// Prints the longest frame: `cargo test --release large_documents -- --ignored
/// --nocapture`.
#[test]
#[ignore = "measures time"]
fn rewriting_large_documents_timing() {
    let item =
        |n: usize| format!(r#"{{"id":{n},"name":"Item {n}","tags":["a","b"],"price":{n}.5}}"#);
    let items: Vec<String> = (0..870_000).map(item).collect();
    let text = format!("[{}]", items.join(","));
    eprintln!("{} MB", text.len() >> 20);
    let mut driver = Driver::new();
    let ctx = driver.harness.ctx.clone();
    let frame = eframe::Frame::_new_kittest();
    driver
        .app()
        .model
        .documents
        .left
        .editor
        .rewrite(Rewrite::new(text));
    for action in [DocumentAction::Format, DocumentAction::Minify] {
        let start = Instant::now();
        driver
            .app()
            .apply(&ctx, &frame, Action::Document(Side::Left, action));
        let mut longest = start.elapsed();
        // Not the comparison that follows.
        while !driver.app().rewriter.is_idle() {
            let frame = Instant::now();
            driver.harness.step();
            longest = longest.max(frame.elapsed());
        }
        eprintln!(
            "{action:?}: {:?}, longest frame {longest:?}",
            start.elapsed()
        );
    }
    let folder = TestFolder::new("timing");
    let path = folder.path("large.json");
    for what in ["new", "replaced"] {
        let start = Instant::now();
        write_text(&path, driver.app().model.documents.left.text()).unwrap();
        eprintln!("saved as {what} file: {:?}", start.elapsed());
    }
}
