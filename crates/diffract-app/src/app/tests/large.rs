//! Reading and searching large files.

use std::io::Write;

use diffract_core::Side;
use eframe::egui::{Key, Modifiers};

use super::driver::{Driver, TestFolder};
use crate::app::{Action, LargeAction, Start};
use crate::model::View;

fn records(range: impl Iterator<Item = usize>, changed: usize) -> String {
    range
        .map(|id| {
            let name = if id == changed { "new name" } else { "name" };
            format!("{{\"id\":{id},\"name\":\"{name}\"}}\n")
        })
        .collect()
}

/// Two files of 3000 records; the second is in reverse order, and record
/// 2500 differs.
fn with_files(folder: &TestFolder) -> Driver {
    let left = folder.write("left.ndjson", &records(0..3000, usize::MAX));
    let right = folder.write("right.ndjson", &records((0..3000).rev(), 2500));
    let mut driver = Driver::new();
    driver.set_view(View::Large);
    driver.app().large.set_file(Side::Left, &left);
    driver.app().large.set_file(Side::Right, &right);
    driver
}

#[test]
fn a_difference_is_shown_in_both_files() {
    let folder = TestFolder::new("record");
    let mut driver = with_files(&folder);
    driver.app().model.settings.record_key = "id".into();
    driver.act(Action::Large(LargeAction::Start));
    driver.act(Action::Large(LargeAction::ViewSample(0)));
    driver.shot("large-record");
    let viewer = driver.app().large.viewer();
    assert!(viewer.lines(Side::Left).contains(&2501));
    assert!(viewer.lines(Side::Right).contains(&500));

    driver.click("Compare fields");
    assert_eq!(driver.total(), Some(1));
    assert_eq!(driver.app().model.settings.view, View::Split);
}

#[test]
fn finds_text_in_both_files() {
    let folder = TestFolder::new("find");
    let mut driver = with_files(&folder);
    driver.act(Action::Large(LargeAction::View(Side::Left)));
    driver.app().large.viewer().fill_search("\"ID\":29");
    driver.click("Find");
    driver.shot("large-find");
    // 29, 290 to 299 and 2900 to 2999.
    let found = |driver: &mut Driver, side| driver.app().large.viewer().found(side);
    assert_eq!(found(&mut driver, Side::Left), (111, Some(30)));
    assert_eq!(found(&mut driver, Side::Right), (111, Some(1)));
    driver.press(Modifiers::NONE, Key::F3);
    assert_eq!(found(&mut driver, Side::Left), (111, Some(291)));
    assert!(driver.app().large.viewer().lines(Side::Left).contains(&291));
    driver.press(Modifiers::SHIFT, Key::F3);
    driver.press(Modifiers::SHIFT, Key::F3);
    assert_eq!(found(&mut driver, Side::Left), (111, Some(3000)));

    driver.app().large.viewer().fill_search("(");
    driver.click("Regex");
    driver.click("Find");
    assert!(driver.shows("This pattern can't be used"));
    driver.click("Back to comparing");
    assert!(driver.shows("Compare files"));
}

#[test]
fn a_file_that_is_too_large_opens_in_the_viewer() {
    let folder = TestFolder::new("too-large");
    let path = folder.path("big.json");
    let mut file = std::fs::File::create(&path).unwrap();
    // One line, as programs write it.
    let part = "{\"id\":12345,\"name\":\"some name\"},".repeat(1 << 15);
    file.write_all(b"[").unwrap();
    for _ in 0..52 {
        file.write_all(part.as_bytes()).unwrap();
    }
    file.write_all(b"{\"last\":1}]").unwrap();
    drop(file);

    let start = Start {
        files: vec![path],
        ..Start::default()
    };
    let mut driver = Driver::with(eframe::egui::vec2(1440.0, 900.0), start);
    assert_eq!(driver.app().model.settings.view, View::Large);
    assert!(driver.app().model.documents.left.is_blank());
    driver.app().large.viewer().fill_search("\"last\"");
    driver.click("Find");
    driver.shot("large-one-line");
    let found = driver.app().large.viewer().found(Side::Left);
    assert_eq!(found, (1, Some(1)));
}

#[test]
fn a_reloaded_file_stays_at_its_place() {
    let folder = TestFolder::new("reload");
    let mut driver = with_files(&folder);
    driver.act(Action::Large(LargeAction::View(Side::Left)));
    driver.app().large.viewer().go_to_line(2000);
    driver.settle();
    let before = driver.app().large.viewer().lines(Side::Left);
    assert!(before.contains(&2000));

    folder.write("left.ndjson", &records(0..3100, usize::MAX));
    // The viewer looks at the file once a second.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    driver.settle();
    driver.click("Reload");
    assert_eq!(driver.app().large.viewer().lines(Side::Left), before);
    driver.app().large.viewer().go_to_line(3100);
    driver.settle();
    let lines = driver.app().large.viewer().lines(Side::Left);
    assert!(lines.contains(&3100));
}
