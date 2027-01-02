//! Runs the app without a window.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use diffract_core::Side;
use eframe::egui::{
    vec2, Event, Key, MissingGlyphPolicy, Modifiers, OutputCommand, PointerButton, Pos2, Theme,
    Vec2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use egui_system_font_provider::SystemFontProvider;

use crate::app::comparing::Pause;
use crate::app::{Action, App, Start};
use crate::model::{Content, Document, Source, View};
use crate::settings::ThemeChoice;
use crate::theme::{code_font, CODE_SIZE};

pub struct Driver {
    pub harness: Harness<'static, App>,
}

impl Driver {
    pub fn new() -> Driver {
        Driver::with(vec2(1440.0, 900.0), Start::default())
    }

    pub fn with(size: Vec2, start: Start) -> Driver {
        let harness = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(1.0)
            // Fast enough for double clicks.
            .with_step_dt(0.05)
            .build_eframe(move |cc| App::new(&cc.egui_ctx, start));
        let mut driver = Driver { harness };
        driver.set_theme(ThemeChoice::Dark);
        driver.settle();
        driver
    }

    pub fn app(&mut self) -> &mut App {
        self.harness.state_mut()
    }

    pub fn set_theme(&mut self, theme: ThemeChoice) {
        self.app().model.settings.theme = Some(theme);
        self.harness.ctx.set_theme(match theme {
            ThemeChoice::Dark => Theme::Dark,
            ThemeChoice::Light => Theme::Light,
        });
    }

    /// The width of a character in the editors and diff views.
    pub fn char_width(&self) -> f32 {
        let font = code_font(CODE_SIZE);
        let ctx = &self.harness.ctx;
        ctx.fonts_mut(|fonts| fonts.glyph_width(&font, '0'))
    }

    /// Use the computer's other fonts too, for text that is not in Latin
    /// letters. It may have none.
    pub fn use_system_fonts(&mut self) {
        let ctx = &self.harness.ctx;
        ctx.add_font_provider(Arc::new(SystemFontProvider::new()));
        ctx.set_missing_glyph_policy(MissingGlyphPolicy::Tofu);
    }

    /// Let everything finish that runs in the background.
    pub fn settle(&mut self) {
        let start = Instant::now();
        self.harness.run_steps(3);
        while !self.is_idle() {
            assert!(start.elapsed() < Duration::from_secs(20), "still busy");
            thread::sleep(Duration::from_millis(2));
            self.harness.step();
        }
        self.harness.run_steps(3);
    }

    fn is_idle(&self) -> bool {
        let app = self.harness.state();
        app.comparer.is_idle()
            && app.rewriter.is_idle()
            && app.files.is_idle()
            && !app.table.is_loading()
            && !app.many.is_loading()
            && !app.large.is_busy()
    }

    pub fn act(&mut self, action: Action) {
        let ctx = self.harness.ctx.clone();
        let frame = eframe::Frame::_new_kittest();
        self.app().apply(&ctx, &frame, action);
        self.settle();
    }

    pub fn set_documents(&mut self, left: &str, right: &str) {
        self.set_named([("before.json", left), ("after.json", right)]);
    }

    pub fn set_named(&mut self, documents: [(&str, &str); 2]) {
        for (side, (name, text)) in Side::BOTH.into_iter().zip(documents) {
            let content = Content {
                text: text.into(),
                source: Some(Source::named(name)),
                ..Content::default()
            };
            self.app().model.documents[side] = Document::new(content);
        }
        let ctx = self.harness.ctx.clone();
        self.app().compare(&ctx, Pause::None);
        self.settle();
    }

    pub fn set_view(&mut self, view: View) {
        self.act(Action::SetView(view));
    }

    /// Click a control by its label, which must be on screen once.
    pub fn click(&mut self, label: &str) {
        self.harness.get_by_label(label).click();
        self.settle();
    }

    /// Click the first of several controls with the same label.
    pub fn click_first(&mut self, label: &str) {
        let node = self.harness.query_all_by_label(label).next();
        node.expect("a control with this label").click();
        self.settle();
    }

    pub fn shows(&self, text: &str) -> bool {
        self.harness.query_all_by_label_contains(text).count() > 0
    }

    pub fn press(&mut self, modifiers: Modifiers, key: Key) {
        self.harness.key_press_modifiers(modifiers, key);
        self.settle();
    }

    pub fn type_text(&mut self, text: &str) {
        self.harness.event(Event::Text(text.into()));
        self.settle();
    }

    fn mouse_button(&mut self, pos: Pos2, pressed: bool) {
        self.harness.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }

    /// Press the mouse at one point and release it at another.
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        for (pos, pressed) in [(from, true), (to, false)] {
            self.harness.event(Event::PointerMoved(pos));
            self.harness.step();
            self.mouse_button(pos, pressed);
            self.harness.step();
        }
    }

    /// Press and release within one frame.
    pub fn tap(&mut self, pos: Pos2) {
        self.harness.event(Event::PointerMoved(pos));
        self.harness.step();
        // Not with `event`, which gives each one a frame of its own.
        let press = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let events = [press(true), press(false)];
        self.harness.input_mut().events.extend(events);
        self.settle();
    }

    pub fn double_click(&mut self, pos: Pos2) {
        self.harness.event(Event::PointerMoved(pos));
        self.harness.step();
        for _ in 0..2 {
            self.mouse_button(pos, true);
            self.mouse_button(pos, false);
            self.harness.step();
        }
    }

    /// Press Ctrl+C and return what was copied.
    pub fn copy(&mut self) -> Option<String> {
        self.harness.event(Event::Copy);
        self.harness.step();
        let commands = &self.harness.output().platform_output.commands;
        commands.iter().find_map(|command| match command {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
    }

    pub fn total(&self) -> Option<usize> {
        let session = self.harness.state().model.session()?;
        Some(session.counts.total())
    }

    /// Everything on screen, for finding out why a test fails.
    #[allow(dead_code)]
    pub fn labels(&self) -> Vec<String> {
        let nodes = self.harness.root().children_recursive();
        nodes
            .filter_map(|node| node.accesskit_node().label())
            .collect()
    }

    /// Save a picture when `DIFFRACT_SHOTS` names a folder.
    pub fn shot(&mut self, name: &str) {
        let Some(folder) = std::env::var_os("DIFFRACT_SHOTS") else {
            return;
        };
        let picture = self.harness.render().expect("the app can be drawn");
        let path = Path::new(&folder).join(format!("{name}.png"));
        picture.save(&path).expect("the picture can be saved");
    }
}

/// A folder that is removed when the test ends.
pub struct TestFolder(PathBuf);

impl TestFolder {
    pub fn new(name: &str) -> TestFolder {
        let name = format!("diffract-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        TestFolder(path)
    }

    /// A new folder in the current one, for pictures that show the path: the
    /// path must not tell who took them.
    pub fn with_short_path(name: &str) -> TestFolder {
        std::fs::create_dir(name).unwrap();
        TestFolder(PathBuf::from(name))
    }

    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
