mod comparing;
mod driver;
mod films;
mod large;
mod layout;
mod recovery;
mod replacing;
mod safety;
mod selecting;

use std::sync::Arc;

use diffract_core::{ChangeKind, Side};
use eframe::egui::{vec2, DroppedFile, Key, Modifiers};

use super::{Action, DocumentAction, LargeAction, ManyAction, Start};
use crate::editor::Rewrite;
use crate::model::labels::{path_label, SortSuggestion};
use crate::model::{ListMode, View};
use crate::settings::ThemeChoice;
use driver::{Driver, TestFolder};

const VIEWS: [(View, &str); 6] = [
    (View::Edit, "edit"),
    (View::Split, "split"),
    (View::Inline, "inline"),
    (View::Table, "table"),
    (View::Many, "many"),
    (View::Large, "large"),
];

fn with_sample() -> Driver {
    let mut driver = Driver::new();
    driver.click("Load the sample");
    driver
}

#[test]
fn starts_empty_and_loads_the_sample() {
    let mut driver = Driver::new();
    driver.shot("empty");
    assert!(driver.shows("Nothing to compare yet"));
    assert_eq!(driver.total(), None);
    driver.click("Load the sample");
    assert!(driver.total().unwrap() > 5);
    assert_eq!(driver.app().model.settings.view, View::Split);
}

#[test]
fn every_view_can_be_drawn_in_both_themes() {
    let mut driver = with_sample();
    for (theme, theme_name) in [(ThemeChoice::Dark, "dark"), (ThemeChoice::Light, "light")] {
        driver.set_theme(theme);
        for (view, name) in VIEWS {
            driver.set_view(view);
            driver.press(Modifiers::NONE, Key::F7);
            driver.shot(&format!("{name}-{theme_name}"));
        }
    }
    driver.set_view(View::Split);
    driver.act(Action::ToggleOptions);
    driver.shot("options-light");
}

#[test]
fn invalid_json_is_explained_where_it_is() {
    let mut driver = Driver::new();
    driver.set_documents("{\"a\": 1,\n \"b\": }", "{}");
    driver.set_view(View::Split);
    driver.shot("invalid-split");
    driver.click_first("Show the error");
    assert_eq!(driver.app().model.settings.view, View::Edit);
    driver.shot("invalid-edit");
    assert!(driver.shows("Original isn't valid JSON"));
}

#[test]
fn steps_through_differences_with_the_keyboard() {
    let mut driver = with_sample();
    let visible = driver.app().model.changes.visible().to_vec();
    driver.press(Modifiers::NONE, Key::F7);
    assert_eq!(driver.app().model.changes.selected(), Some(visible[0]));
    driver.press(Modifiers::ALT, Key::ArrowDown);
    assert_eq!(driver.app().model.changes.selected(), Some(visible[1]));
    driver.press(Modifiers::SHIFT, Key::F7);
    driver.press(Modifiers::SHIFT, Key::F7);
    let last = visible.last().copied();
    assert_eq!(driver.app().model.changes.selected(), last);
}

#[test]
fn typing_in_an_editor_compares_again() {
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[1]");
    assert_eq!(driver.total(), Some(0));
    assert!(driver.shows("Identical"));
    driver.app().model.documents.right.editor.focus();
    driver.settle();
    driver.press(Modifiers::COMMAND, Key::End);
    driver.press(Modifiers::NONE, Key::ArrowLeft);
    driver.type_text(", 2");
    assert_eq!(driver.app().model.documents.right.text(), "[1, 2]");
    assert_eq!(driver.total(), Some(1));
}

#[test]
fn filtering_from_the_editors_opens_the_diff() {
    let mut driver = with_sample();
    driver.set_view(View::Edit);
    let all = driver.total().unwrap();
    driver.press(Modifiers::COMMAND, Key::F);
    driver.type_text("email");
    assert_eq!(driver.app().model.settings.view, View::Split);
    assert!(driver.total().unwrap() < all);
    driver.shot("filter");
    driver.type_text("zzz");
    driver.shot("filter-nothing");
    assert!(driver.shows("No fields match"));
    driver.click("Clear the filter");
    assert_eq!(driver.total(), Some(all));
}

#[test]
fn replacing_a_document_can_be_undone() {
    let mut driver = with_sample();
    let total = driver.total();
    driver.act(Action::ClearBoth);
    assert_eq!(driver.total(), None);
    assert!(driver.shows("Both documents cleared"));
    driver.shot("cleared");
    driver.click("Undo");
    assert_eq!(driver.total(), total);
}

#[test]
fn selection_survives_a_new_comparison() {
    let mut driver = Driver::new();
    driver.set_documents(r#"{"a":1,"b":2,"c":3}"#, r#"{"a":2,"b":3,"c":4}"#);
    driver.press(Modifiers::NONE, Key::F7);
    driver.press(Modifiers::NONE, Key::F7);
    let path = |driver: &mut Driver| {
        let change = driver.app().model.selected_change();
        change.map(|c| path_label(c.path()).to_string())
    };
    assert_eq!(path(&mut driver).as_deref(), Some("b"));
    driver.act(Action::IgnorePath("a".into()));
    assert_eq!(driver.total(), Some(2));
    assert_eq!(path(&mut driver).as_deref(), Some("b"));
}

#[test]
fn a_kind_that_is_gone_stops_filtering_the_list() {
    let mut driver = Driver::new();
    driver.set_documents(r#"{"a":1}"#, r#"{"a":2,"b":3}"#);
    driver.app().model.changes.kind = Some(ChangeKind::Added);
    driver.act(Action::ListChanged);
    driver.set_documents(r#"{"a":1}"#, r#"{"a":2}"#);
    assert_eq!(driver.app().model.changes.kind, None);
    assert_eq!(driver.app().model.changes.visible().len(), 1);
}

#[test]
fn sort_rules_from_the_details_line_arrays_up() {
    let mut driver = Driver::new();
    driver.set_documents(
        r#"[{"id":1,"n":"a"},{"id":2,"n":"b"}]"#,
        r#"[{"id":2,"n":"b"},{"id":1,"n":"a"}]"#,
    );
    assert!(driver.total().unwrap() > 0);
    driver.act(Action::SortArray(SortSuggestion {
        path: String::new(),
        field: "id".into(),
    }));
    assert_eq!(driver.total(), Some(0));
    driver.shot("sort-rule");
}

#[test]
fn formatting_and_sorting_change_the_text() {
    let mut driver = Driver::new();
    driver.set_documents(r#"{"b":[3,1,2]}"#, "{}");
    let left = Side::Left;
    driver.act(Action::Document(left, DocumentAction::Sort));
    assert!(driver.shows("Set up a sort rule first"));
    driver.app().model.settings.options.sort_array("b", "");
    driver.act(Action::Document(left, DocumentAction::Sort));
    driver.act(Action::Document(left, DocumentAction::Minify));
    assert_eq!(driver.app().model.documents.left.text(), r#"{"b":[1,2,3]}"#);
    driver.act(Action::Document(left, DocumentAction::Format));
    assert_eq!(driver.app().model.documents.left.editor.line_count(), 7);
}

#[test]
fn opens_the_files_it_is_started_with() {
    let folder = TestFolder::new("start");
    let files = vec![folder.write("a.json", "[1]"), folder.write("b.json", "[2]")];
    let smoke_file = folder.path("smoke.json");
    let start = Start {
        files,
        settings: None,
        recovery: None,
        smoke_file: Some(smoke_file.clone()),
    };
    let mut driver = Driver::with(vec2(960.0, 600.0), start);
    assert_eq!(driver.total(), Some(1));
    assert_eq!(driver.app().model.settings.view, View::Split);
    driver.shot("smallest-window");
    let summary = std::fs::read_to_string(smoke_file).unwrap();
    assert!(summary.contains(r#""modified":1"#), "{summary}");
}

#[test]
fn a_missing_file_is_reported() {
    let start = Start {
        files: vec!["no such folder/x.json".into()],
        ..Start::default()
    };
    let driver = Driver::with(vec2(1440.0, 900.0), start);
    assert!(driver.shows("Couldn't open x.json"));
}

#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|error| error.to_string())
    }
}

#[test]
fn two_dropped_files_fill_both_sides() {
    let folder = TestFolder::new("drop");
    let mut driver = Driver::new();
    let files = [
        folder.write("a.json", "[1]"),
        folder.write("b.json", "[2, 3]"),
    ];
    let files = files.map(|path| Arc::new(Dropped(path)) as _);
    driver.harness.input_mut().dropped_files = files.into();
    driver.settle();
    assert_eq!(driver.total(), Some(2));
    assert_eq!(driver.app().model.documents.left.name(Side::Left), "a.json");
}

#[test]
fn settings_are_kept_between_starts() {
    let folder = TestFolder::new("settings");
    let path = folder.path("settings.json");
    let start = || Start {
        settings: Some(path.clone()),
        ..Start::default()
    };
    let size = vec2(1440.0, 900.0);
    let mut driver = Driver::with(size, start());
    driver.act(Action::IgnorePath("**.time".into()));
    driver.set_view(View::Inline);
    drop(driver);

    let mut driver = Driver::with(size, start());
    let settings = &driver.app().model.settings;
    assert_eq!(settings.view, View::Inline);
    let ignored: Vec<&str> = settings.options.ignored_paths().collect();
    assert_eq!(ignored, ["**.time"]);
}

#[test]
fn compares_with_several_files_and_opens_one() {
    let mut driver = Driver::new();
    driver.set_documents(r#"{"host":"a","port":1}"#, "");
    driver.set_view(View::Many);
    for (name, text) in [
        ("staging.json", r#"{"host":"b","port":1}"#),
        ("test.json", r#"{"host":"a","port":2,"debug":true}"#),
        ("broken.json", "{"),
    ] {
        driver.app().many.add(name, text.into());
    }
    driver.settle();
    assert!(driver.app().many.has_result());
    driver.shot("many-files");
    driver.act(Action::Many(ManyAction::OpenPair {
        target: 1,
        path: "port".into(),
    }));
    assert_eq!(driver.app().model.settings.view, View::Split);
    let selected = driver.app().model.selected_change().unwrap();
    assert_eq!(selected.path(), "port");
}

#[test]
fn compares_large_files_and_opens_a_record() {
    let folder = TestFolder::new("large");
    let line = |id: usize, name: &str| format!("{{\"id\":{id},\"name\":\"{name}\"}}\n");
    let left: String = (0..2000).map(|id| line(id, "same")).collect();
    let right = (1..2010).rev();
    let right: String = right
        .map(|id| line(id, if id % 100 == 0 { "new" } else { "same" }))
        .collect();
    let mut driver = Driver::new();
    driver.set_view(View::Large);
    for (side, name, text) in [(Side::Left, "l", left), (Side::Right, "r", right)] {
        let path = folder.write(&format!("{name}.ndjson"), &text);
        driver.app().large.set_file(side, &path);
    }
    driver.app().model.settings.record_key = "id".into();
    driver.act(Action::Large(LargeAction::Start));
    driver.shot("large-results");
    let counts = &driver.app().large.outcome().unwrap().counts;
    assert_eq!((counts.changed, counts.added, counts.removed), (19, 10, 1));
    let samples = &driver.app().large.outcome().unwrap().samples;
    let changed = samples.iter().position(|s| s.changes.len() == 1).unwrap();
    driver.act(Action::Large(LargeAction::OpenSample(changed)));
    assert_eq!(driver.total(), Some(1));
}

#[test]
fn groups_open_and_close_from_the_list() {
    let mut driver = Driver::new();
    let item = |n: usize, price: usize| format!(r#"{{"id":{n},"price":{price}}}"#);
    let items = |by: usize| {
        (0..20)
            .map(|n| item(n, n * by))
            .collect::<Vec<_>>()
            .join(",")
    };
    driver.set_documents(&format!("[{}]", items(2)), &format!("[{}]", items(3)));
    let rows = |driver: &mut Driver| driver.app().model.changes.rows().len();
    assert_eq!(driver.total(), Some(19));
    assert_eq!(rows(&mut driver), 1);
    driver.act(Action::ToggleGroup(0));
    assert_eq!(rows(&mut driver), 20);
    driver.press(Modifiers::NONE, Key::F7);
    driver.shot("group");
    driver.app().model.settings.list_mode = ListMode::All;
    driver.act(Action::ListChanged);
    assert_eq!(rows(&mut driver), 19);
}

#[test]
fn a_table_can_be_sorted_by_its_header() {
    let mut driver = with_sample();
    driver.set_view(View::Table);
    let header = eframe::egui::pos2(400.0, 99.0);
    driver.harness.hover_at(header);
    driver.harness.run_steps(2);
    driver.harness.drag_at(header);
    driver.harness.drop_at(header);
    driver.settle();
    driver.shot("table-sorted");
    assert!(driver.app().table.is_sorted());
}

#[test]
fn deep_and_wide_documents_do_not_break_the_views() {
    let mut driver = Driver::new();
    let deep = format!("{}1{}", "[".repeat(5000), "]".repeat(5000));
    let wide = format!("{{\"text\": \"{}\"}}", "x".repeat(2_000_000));
    driver.set_documents(&deep, &wide);
    for (view, _) in VIEWS {
        driver.set_view(view);
    }
    driver.act(Action::ClearBoth);
    driver.act(Action::Undo(None));
    driver.act(Action::Document(Side::Left, DocumentAction::Clear));
}

#[test]
fn a_step_taken_as_a_comparison_finishes_shows_a_difference_that_exists() {
    for view in [View::Split, View::Inline, View::Table] {
        let mut driver = Driver::new();
        let numbers = |from: usize| {
            let rows: Vec<_> = (0..9).map(|n| format!("{{\"n\":{}}}", n + from)).collect();
            format!("[{}]", rows.join(","))
        };
        driver.set_documents(&numbers(0), &numbers(100));
        driver.set_view(view);
        driver.act(Action::Step(-1));
        let after = driver.app().model.comparison.clone();
        driver.set_documents("[{\"n\":1}]", "[{\"n\":2}]");
        let small = driver.app().model.comparison.clone().unwrap();
        // Back to many differences, with the last one about to be shown.
        driver.set_documents(&numbers(0), &numbers(100));
        assert!(after.is_some());
        let ctx = driver.harness.ctx.clone();
        let frame = eframe::Frame::_new_kittest();
        driver.app().apply(&ctx, &frame, Action::Step(-1));
        driver.app().show_comparison(small);
        driver.settle();
        driver.act(Action::Step(1));
        assert_eq!(driver.app().model.changes.selected(), Some(0));
    }
}

#[test]
fn undo_leaves_the_other_document_alone() {
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[2]");
    driver.act(Action::Document(Side::Left, DocumentAction::Clear));
    let typed = |app: &mut super::App| {
        app.model
            .documents
            .right
            .editor
            .rewrite(Rewrite::new("[2, 3]".into()))
    };
    typed(driver.app());
    driver.act(Action::Undo(None));
    let documents = &driver.app().model.documents;
    assert_eq!(documents.left.text(), "[1]");
    assert_eq!(documents.right.text(), "[2, 3]");
}

#[test]
fn undo_follows_documents_that_were_swapped() {
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[2]");
    driver.act(Action::Document(Side::Left, DocumentAction::Clear));
    driver.act(Action::Swap);
    // First the swap is taken back, then what came before it.
    driver.act(Action::Undo(None));
    assert!(driver.app().model.documents.left.is_blank());
    driver.act(Action::Undo(None));
    let documents = &driver.app().model.documents;
    assert_eq!(documents.left.text(), "[1]");
    assert_eq!(documents.right.text(), "[2]");
}

#[test]
fn an_old_comparison_is_not_kept_for_a_hidden_table() {
    let mut driver = with_sample();
    driver.set_view(View::Table);
    let old = Arc::downgrade(driver.app().model.comparison.as_ref().unwrap());
    driver.set_view(View::Split);
    driver.set_documents("[1]", "[2]");
    assert!(old.upgrade().is_none());
}

#[test]
fn undo_does_not_throw_away_what_was_typed_since() {
    let mut driver = Driver::new();
    driver.set_documents("[1]", "[2]");
    driver.act(Action::ClearBoth);
    driver
        .app()
        .model
        .documents
        .left
        .editor
        .rewrite(Rewrite::new("[\"typed\"]".into()));
    driver.act(Action::Document(Side::Left, DocumentAction::Edited));
    assert!(driver.shows("Undo"));
    driver.act(Action::Undo(None));
    let documents = &driver.app().model.documents;
    assert_eq!(documents.left.text(), "[\"typed\"]");
    assert_eq!(documents.right.text(), "[2]");
}

#[test]
fn a_file_keeps_its_side_when_the_other_cannot_be_read() {
    let folder = TestFolder::new("half");
    let start = Start {
        files: vec![folder.path("missing.json"), folder.write("b.json", "[2]")],
        ..Start::default()
    };
    let mut driver = Driver::with(vec2(1440.0, 900.0), start);
    assert!(driver.shows("Couldn't open missing.json"));
    let documents = &driver.app().model.documents;
    assert!(documents.left.is_blank());
    assert_eq!(documents.right.text(), "[2]");
}

#[test]
fn a_tap_between_two_frames_places_the_caret() {
    let mut driver = Driver::new();
    driver.set_view(View::Edit);
    driver.tap(eframe::egui::pos2(300.0, 300.0));
    driver.type_text("[1]");
    assert_eq!(driver.app().model.documents.left.text(), "[1]");
}

#[test]
fn stepping_scrolls_sideways_to_what_differs() {
    let mut driver = Driver::new();
    let line = |end: &str| format!("[\"{}{end}\"]", "x".repeat(300));
    driver.set_documents(&line("old"), &line("new"));
    for view in [View::Split, View::Inline] {
        driver.set_view(view);
        driver.act(Action::Step(1));
        driver.shot(&format!("sideways-{view:?}"));
        assert!(driver.app().diff.is_scrolled_sideways(view));
    }
}

#[test]
fn the_selected_difference_is_visible_in_the_list() {
    let mut driver = Driver::new();
    let list = |plus: usize| {
        let items: Vec<_> = (0..40).map(|n| format!("\"k{n}\":{}", n + plus)).collect();
        format!("{{{}}}", items.join(","))
    };
    driver.set_documents(&list(0), &list(100));
    driver.act(Action::Step(-1));
    driver.shot("last-in-list");
    let (scrolled, height) = driver.app().sidebar.list_position();
    assert!(
        scrolled + height >= 40.0 * 58.0 - 1.0,
        "{scrolled} {height}"
    );
}
