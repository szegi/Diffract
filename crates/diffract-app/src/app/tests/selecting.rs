//! Selecting text in the diff views.

use eframe::egui::{pos2, vec2, Key, Modifiers, Pos2, Role};

use egui_kittest::kittest::Queryable;

use super::driver::Driver;
use crate::model::View;

const LEFT: &str = "{\n  \"name\": \"Ann\",\n  \"city\": \"Łódź\",\n  \"n\": 1\n}";
const RIGHT: &str = "{\n  \"name\": \"Ann\",\n  \"city\": \"Kraków\",\n  \"n\": 1\n}";

/// Where characters are on screen, by line and column. The text starts
/// `left` points from the edge of the pane.
fn text_grid(driver: &Driver, pane: &str, left: f32) -> impl Fn(usize, f32) -> Pos2 {
    let origin = driver.harness.get_by_label(pane).rect().min;
    let width = driver.char_width();
    move |line, column| {
        let x = origin.x + left + column * width;
        pos2(x, origin.y + 20.0 * line as f32 + 10.0)
    }
}

#[test]
fn dragging_over_a_diff_selects_text_to_copy() {
    let mut driver = Driver::new();
    driver.set_documents(LEFT, RIGHT);
    driver.set_view(View::Split);
    let at = text_grid(&driver, "Original lines", 54.0 + 10.0);
    // From “Ann” to the middle of the next line, and backwards.
    for (from, to) in [(at(1, 11.0), at(2, 8.0)), (at(2, 8.0), at(1, 11.0))] {
        driver.drag(from, to);
        assert_eq!(driver.copy().as_deref(), Some("Ann\",\n  \"city\""));
    }
    driver.shot("selection");
    // Selecting is not clicking.
    assert_eq!(driver.app().model.changes.selected(), None);

    driver.press(Modifiers::COMMAND, Key::A);
    assert_eq!(driver.copy().unwrap().trim_end(), LEFT);

    // The lines are others after a new comparison.
    driver.set_documents(RIGHT, LEFT);
    assert_eq!(driver.copy(), None);
}

#[test]
fn the_inline_view_copies_both_versions() {
    let mut driver = Driver::new();
    driver.set_documents(LEFT, RIGHT);
    driver.set_view(View::Inline);
    let at = text_grid(&driver, "All lines", 98.0 + 18.0 + 10.0);
    driver.drag(at(2, 10.0), at(3, 18.0));
    let expected = "\"Łódź\",\n  \"city\": \"Kraków\"";
    assert_eq!(driver.copy().as_deref(), Some(expected));
}

#[test]
fn a_double_click_selects_a_word_and_a_click_nothing() {
    let mut driver = Driver::new();
    driver.set_documents(LEFT, RIGHT);
    driver.set_view(View::Split);
    let at = text_grid(&driver, "Original lines", 54.0 + 10.0);
    driver.double_click(at(2, 12.0));
    assert_eq!(driver.copy().as_deref(), Some("Łódź"));
    let other = at(1, 4.0);
    driver.drag(other, other);
    assert_eq!(driver.copy(), None);
}

#[test]
fn a_double_click_selects_a_word_in_an_editor() {
    let mut driver = Driver::new();
    driver.set_documents(LEFT, RIGHT);
    let editor = driver
        .harness
        .get_by_role_and_label(Role::TextInput, "Original")
        .rect()
        .min;
    driver.double_click(editor + eframe::egui::vec2(45.0, 38.0));
    assert_eq!(driver.copy().as_deref(), Some("name"));
}

/// The toolkit draws text from right to left, but does not know where its
/// characters are.
#[test]
fn clicks_find_their_place_beside_text_from_right_to_left() {
    let line = "{\"k\": \"שלום עולם 123\", \"id\": 1}";
    let mut driver = Driver::new();
    driver.use_system_fonts();
    driver.set_documents(line, line);
    let editor = driver
        .harness
        .get_by_role_and_label(Role::TextInput, "Original")
        .rect()
        .min;
    let width = driver.char_width();
    let at = |column: f32| editor + vec2(12.0 + column * width, 18.0);
    // The number is on the left of the words.
    driver.double_click(at(8.5));
    assert_eq!(driver.copy().as_deref(), Some("123"));
    driver.press(Modifiers::NONE, Key::End);
    driver.type_text("!");
    driver.tap(at(8.0));
    driver.type_text("0");
    let text = driver.app().model.documents.left.text().to_string();
    assert!(
        text.contains("עולם 0123\"") || text.contains("עולם 1023\""),
        "{text}"
    );
    driver.shot("right-to-left");

    driver.set_documents(line, line);
    driver.set_view(View::Split);
    let at = text_grid(&driver, "Original lines", 54.0 + 10.0);
    driver.double_click(at(1, 8.5 + 1.0));
    assert_eq!(driver.copy().as_deref(), Some("123"));
    driver.shot("right-to-left-diff");
}
