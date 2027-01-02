//! Whether everything can be reached and says what it should.

use diffract_core::Side;
use eframe::egui::{vec2, Role};
use egui_kittest::kittest::{NodeT, Queryable};

use super::driver::{Driver, TestFolder};
use crate::app::files::FileEvent;
use crate::app::{Action, Start};
use crate::model::{FilterMode, View};

/// The smallest window.
const SMALL: eframe::egui::Vec2 = vec2(960.0, 600.0);

#[test]
fn everything_can_be_reached_in_the_smallest_window() {
    let mut driver = Driver::with(SMALL, Start::default());
    driver.set_documents("[1]", "[2]");
    driver.shot("small-edit");
    let inside = |driver: &Driver, label: &str| {
        let nodes: Vec<_> = driver.harness.query_all_by_label(label).collect();
        assert!(!nodes.is_empty(), "there is no {label}");
        let window = eframe::egui::Rect::from_min_size(Default::default(), SMALL);
        for node in nodes {
            assert!(
                window.contains_rect(node.rect()),
                "{label}: {:?}",
                node.rect()
            );
        }
    };
    // One menu in each half, which holds what does not fit.
    let menus: Vec<_> = driver.harness.query_all_by_label("More…").collect();
    assert_eq!(menus.len(), 2);
    let side = |index: usize| menus[index].rect().right();
    assert!(
        side(0)
            < driver
                .harness
                .query_all_by_label("Open")
                .nth(1)
                .unwrap()
                .rect()
                .left()
    );
    drop(menus);
    driver.click_first("More…");
    for label in ["Copy", "Minify", "Sort", "Clear"] {
        inside(&driver, label);
    }
    // The toolbar has one too, for both documents.
    let clear = driver.harness.query_all_by_label("Clear").last();
    clear.expect("it is in the menu").click();
    driver.settle();
    assert!(driver.app().model.documents.left.is_blank());

    driver
        .app()
        .model
        .settings
        .options
        .sort_array("items", "name");
    driver.act(Action::ToggleOptions);
    driver.shot("small-options");
    for label in ["Structure", "Values", "Ignore paths", "Input and layout"] {
        let mut nodes = driver.harness.query_all_by_role(Role::Label);
        let node = nodes.find(|n| n.accesskit_node().value().as_deref() == Some(label));
        let rect = node.expect(label).rect();
        assert!(rect.right() < SMALL.x, "{label}: {rect:?}");
    }
}

#[test]
fn sort_rules_have_room_for_paths() {
    for size in [SMALL, vec2(1440.0, 900.0)] {
        let mut driver = Driver::with(size, Start::default());
        let options = &mut driver.app().model.settings.options;
        options.sort_array("orders[*].lines", "product.name");
        driver.act(Action::ToggleOptions);
        for text in ["orders[*].lines", "product.name"] {
            let mut fields = driver.harness.query_all_by_role(Role::TextInput);
            let field = fields.find(|n| n.accesskit_node().value().as_deref() == Some(text));
            let width = field.expect(text).rect().width();
            assert!(width >= 170.0, "{text}: {width}");
        }
        driver.shot(&format!("sort-rules-{}", size.x));
    }
}

#[test]
fn differences_that_are_not_listed_are_explained() {
    let mut driver = Driver::new();
    driver.set_documents(r#"{"a": 1}"#, r#"{"a": 2}"#);
    driver.act(Action::Step(1));
    assert!(driver.shows("Copy path"));
    driver.app().model.changes.query = "zzz".into();
    driver.act(Action::ListChanged);
    assert!(driver.shows("No differences match"));
    assert!(!driver.shows("Copy path"));
    driver.click("Show all differences");
    assert_eq!(driver.app().model.changes.visible().len(), 1);
    assert!(driver.shows("Copy path"));
}

#[test]
fn large_files_have_no_list_of_other_documents() {
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[2]");
    assert!(driver.shows("1 difference"));
    driver.set_view(View::Large);
    assert!(!driver.shows("1 difference"));
    driver.set_view(View::Split);
    assert!(driver.shows("1 difference"));
}

#[test]
fn documents_on_their_way_are_not_called_empty() {
    let mut driver = Driver::new();
    driver.app().model.is_opening = true;
    let model = &mut driver.app().model;
    assert_eq!(model.progress(), Some("Opening…"));
    model.is_opening = false;
    assert_eq!(model.progress(), None);
    for side in Side::BOTH {
        model.documents[side]
            .editor
            .rewrite(crate::editor::Rewrite::new("[1]".into()));
    }
    assert_eq!(model.progress(), Some("Comparing…"));
}

#[test]
fn a_filter_without_matches_says_what_it_looked_at() {
    let mut driver = Driver::new();
    driver.set_documents(r#"{"name": 1}"#, r#"{"name": 2}"#);
    driver.set_view(View::Split);
    driver.app().model.settings.filter_mode = FilterMode::Values;
    driver.app().model.filter_query = "name".into();
    driver.act(Action::FilterEdited { is_typing: false });
    assert!(driver.shows("Neither document has a value containing “name”"));
}

#[test]
fn items_shown_in_another_order_are_pointed_out() {
    let mut driver = Driver::new();
    driver.app().model.settings.options.array_match_key = "id".into();
    driver.set_documents(r#"[{"id":1},{"id":2}]"#, r#"[{"id":2},{"id":1}]"#);
    for view in [View::Split, View::Inline] {
        driver.set_view(view);
        driver.shot(&format!("lined-up-{view:?}"));
    }
    assert!(driver.app().model.session().unwrap().is_lined_up());
    driver.set_documents("[1]", "[2]");
    assert!(!driver.app().model.session().unwrap().is_lined_up());
}

#[test]
fn targets_go_to_the_next_line_as_a_whole() {
    let folder = TestFolder::new("targets");
    let names = [
        "a.json",
        "production.json",
        "staging.json",
        "test.json",
        "x.json",
    ];
    let long = format!("{}.json", "long-name-".repeat(12));
    let names = names.into_iter().chain([long.as_str()]);
    let files: Vec<_> = names.map(|name| folder.write(name, "[1, 2]")).collect();
    for size in [SMALL, vec2(1440.0, 900.0)] {
        let mut driver = Driver::with(size, Start::default());
        driver.set_documents("[1]", "[2]");
        driver.set_view(View::Many);
        let ctx = driver.harness.ctx.clone();
        let app = driver.app();
        app.files.read(&ctx, files.clone(), FileEvent::Targets);
        driver.settle();
        driver.shot(&format!("targets-{}", size.x));
        let buttons = driver.harness.query_all_by_role(Role::Button);
        let names = buttons.filter_map(|node| {
            let name = node.accesskit_node().label()?;
            name.starts_with("Remove ").then(|| node.rect())
        });
        let rects: Vec<_> = names.collect();
        assert_eq!(rects.len(), files.len());
        for rect in rects {
            // A squeezed target has its button far down.
            assert!(
                rect.bottom() < 200.0 && rect.right() < size.x - 340.0,
                "{rect:?}"
            );
        }
    }
}
