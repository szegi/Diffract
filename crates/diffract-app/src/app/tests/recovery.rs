//! What is left after a crash.

use diffract_core::Side;
use eframe::App as _;

use super::driver::{Driver, TestFolder};
use super::safety::{saved, type_into};
use crate::app::files::{FileEvent, Saved};
use crate::app::Start;
use crate::model::View;

fn start(folder: &TestFolder) -> Driver {
    let start = Start {
        recovery: Some(folder.path("recovery")),
        ..Start::default()
    };
    Driver::with(eframe::egui::vec2(1200.0, 800.0), start)
}

fn copies(folder: &TestFolder) -> usize {
    std::fs::read_dir(folder.path("recovery")).map_or(0, |folders| folders.count())
}

#[test]
fn documents_that_stop_the_app_are_not_opened_forever() {
    let folder = TestFolder::new("recovery-loop");
    let mut driver = start(&folder);
    type_into(&mut driver, Side::Left, "[1]");
    wait(&mut driver);
    drop(driver);
    for is_restored in [true, true, false] {
        // Each of them stops right away.
        let text = start(&folder).app().model.documents.left.text().to_string();
        assert_eq!(text == "[1]", is_restored);
    }
    assert_eq!(copies(&folder), 1, "the text is not thrown away");
}

#[test]
fn nothing_stays_of_documents_that_were_saved() {
    let folder = TestFolder::new("recovery-saved");
    let mut driver = start(&folder);
    let state = type_into(&mut driver, Side::Left, "[1]");
    wait(&mut driver);
    let event = Saved {
        message: String::new(),
        state: Some(state),
    };
    saved(&mut driver, FileEvent::Saved(event, "new.json".into()));
    wait(&mut driver);
    drop(driver);
    assert_eq!(copies(&folder), 1);
    assert!(start(&folder).app().model.documents.left.is_blank());
    assert_eq!(copies(&folder), 0);
}

/// Longer than changes wait for their copy.
fn wait(driver: &mut Driver) {
    for _ in 0..8 {
        driver.harness.run_steps(20);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn documents_come_back_after_a_crash() {
    let folder = TestFolder::new("recovery");
    let mut driver = start(&folder);
    driver.set_documents("[1]", "[2]");
    wait(&mut driver);
    assert_eq!(copies(&folder), 0, "nothing would be lost");
    type_into(&mut driver, Side::Right, "[3, \"ż\"]");
    wait(&mut driver);
    assert_eq!(copies(&folder), 1);

    // Another window has nothing to do with it.
    let mut other = start(&folder);
    assert!(other.app().model.documents.right.is_blank());
    other.app().on_exit();
    drop(other);
    // Not closed properly.
    drop(driver);

    let mut driver = start(&folder);
    let documents = &driver.app().model.documents;
    assert_eq!(documents.right.text(), "[3, \"ż\"]");
    assert_eq!(documents.right.name(Side::Right), "after.json");
    assert!(documents.right.is_unsaved());
    assert!(documents.left.is_blank());
    assert!(driver.shows("Restored Modified"));
    assert_eq!(driver.app().model.settings.view, View::Edit);
    wait(&mut driver);
    assert_eq!(copies(&folder), 1, "the old copy is replaced");

    driver.app().on_exit();
    assert_eq!(copies(&folder), 0);
    drop(driver);
    assert!(start(&folder).app().model.documents.right.is_blank());
}
