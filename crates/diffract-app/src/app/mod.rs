//! The window: it draws the views, collects what they ask for, and does it.

mod action;
mod apply;
mod closing;
mod comparing;
mod documents;
mod drops;
mod export;
mod files;
mod navigation;
mod recovery;
mod replacing;
mod rewriting;
mod shortcuts;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use diffract_core::Side;
use eframe::egui::{pos2, vec2, CentralPanel, Color32, Context, Frame as Fill, Panel, Rect, Ui};
use eframe::Frame;

pub use action::{Action, CloseChoice, DocumentAction, Export, LargeAction, ManyAction};
use closing::Closing;
use comparing::{Comparer, Pause};
use files::{FileEvent, FileTasks};
use recovery::Recovery;
use replacing::Replacements;
use rewriting::Rewriter;

use crate::chrome::{
    show_close_question, show_options, show_status_bar, Toasts, Toolbar, ToolbarState,
};
use crate::model::{Model, View};
use crate::settings::SettingsFile;
use crate::sidebar::Sidebar;
use crate::theme::{self, Palette};
use crate::views::{edit, show_if_empty, DiffViews, LargeView, ManyView, TableView};

const LEAST_SIDEBAR: f32 = 240.0;

/// How the app is started.
#[derive(Default)]
pub struct Start {
    /// Documents to open, Original first.
    pub files: Vec<PathBuf>,
    /// Where settings are kept; `None` keeps them in memory only.
    pub settings: Option<PathBuf>,
    /// Where copies of unsaved documents are kept; `None` keeps none.
    pub recovery: Option<PathBuf>,
    /// Write a summary of every comparison here, for automatic tests.
    pub smoke_file: Option<PathBuf>,
}

pub struct App {
    model: Model,
    settings_file: Option<SettingsFile>,

    toolbar: Toolbar,
    are_options_open: bool,
    sidebar: Sidebar,
    diff: DiffViews,
    table: TableView,
    many: ManyView,
    large: LargeView,
    toasts: Toasts,

    comparer: Comparer,
    rewriter: Rewriter,
    files: FileTasks,
    replacements: Replacements,
    recovery: Option<Recovery>,
    closing: Closing,
    /// The document that had the focus last.
    focused_side: Side,
    /// The path of a difference to jump to when the next comparison is done.
    select_after_comparing: Option<String>,
    /// What to export when the next comparison is done.
    waiting_export: Option<Export>,
    smoke_file: Option<PathBuf>,
}

impl App {
    pub fn new(ctx: &Context, start: Start) -> App {
        theme::install(ctx);
        let mut toasts = Toasts::default();
        let mut model = Model::default();
        let settings_file = start.settings.map(|path| {
            let (file, problem) = SettingsFile::load(path);
            if let Some(problem) = problem {
                toasts.show(problem);
            }
            file
        });
        if let Some(file) = &settings_file {
            model.settings = file.settings().clone();
        }
        ctx.set_theme(model.settings.theme_preference());
        let mut table = TableView::default();
        if let Some(array) = &model.settings.table_array {
            table.show_array(array.into());
        }
        let mut app = App {
            model,
            settings_file,
            toolbar: Toolbar::default(),
            are_options_open: false,
            sidebar: Sidebar::default(),
            diff: DiffViews::default(),
            table,
            many: ManyView::default(),
            large: LargeView::default(),
            toasts,
            comparer: Comparer::default(),
            rewriter: Rewriter::default(),
            files: FileTasks::default(),
            replacements: Replacements::default(),
            recovery: start.recovery.map(Recovery::new),
            closing: Closing::default(),
            focused_side: Side::Left,
            select_after_comparing: None,
            waiting_export: None,
            smoke_file: start.smoke_file,
        };
        app.compare(ctx, Pause::None);
        if start.files.is_empty() {
            app.look_for_lost(ctx);
        } else {
            let files = start.files.into_iter().take(2).collect();
            app.files.read(ctx, files, FileEvent::Started);
        }
        app
    }

    fn compare(&mut self, ctx: &Context, pause: Pause) {
        self.comparer.schedule(ctx, &self.model, pause);
    }

    /// Take in what background work has finished.
    fn receive(&mut self, ctx: &Context, frame: &Frame) {
        for event in self.files.poll() {
            self.handle_file_event(ctx, frame, event);
        }
        self.model.is_opening = self.files.is_reading();
        self.receive_rewrites(ctx);
        match self.comparer.update(ctx, &self.model) {
            Some(Ok(comparison)) => {
                self.show_comparison(comparison);
                if let Some(what) = self.waiting_export.take() {
                    self.export(ctx, frame, what);
                }
            }
            Some(Err(error)) => {
                self.waiting_export = None;
                self.toasts.show(format!("Comparison failed: {error}"));
            }
            None => {}
        }
    }

    fn draw(&mut self, ui: &mut Ui, frame: &Frame, actions: &mut Vec<Action>) {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        let bar = |id: &'static str| Panel::top(id).frame(Fill::NONE).show_separator_line(false);
        bar("toolbar").show(ui, |ui| {
            let state = ToolbarState {
                are_options_open: self.are_options_open,
            };
            self.toolbar.show(ui, &mut self.model, &state, actions);
        });
        if self.are_options_open {
            bar("options").show(ui, |ui| show_options(ui, &mut self.model, actions));
        }
        let status = Panel::bottom("status").frame(Fill::NONE);
        status.show(ui, |ui| show_status_bar(ui, &self.model));

        // The large files have differences of their own.
        if self.model.settings.view != View::Large {
            self.draw_sidebar(ui, actions);
        }

        let background = Fill::new().fill(theme::palette(ui).bg);
        let stage = CentralPanel::no_frame().frame(background).show(ui, |ui| {
            self.draw_view(ui, actions);
        });
        let stage = stage.response.rect;
        if self.closing == Closing::Asking {
            show_close_question(ui.ctx(), &self.model, actions);
        } else {
            self.handle_drops(ui.ctx(), frame, stage);
        }
        let ctx = ui.ctx();
        let is_view_busy = match self.model.settings.view {
            View::Table => self.table.is_busy(ctx),
            View::Many => self.many.is_busy(ctx),
            _ => false,
        };
        if is_view_busy || self.comparer.is_busy(ctx) || self.rewriter.is_busy(ctx) {
            paint_activity(ui, stage);
        }
        self.toasts.draw(ui.ctx(), actions);
    }

    fn draw_sidebar(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let most = (ui.available_width() * 0.6).max(LEAST_SIDEBAR);
        let sidebar = Panel::right("sidebar")
            .frame(Fill::NONE)
            .default_size(self.model.settings.sidebar_width)
            .size_range(LEAST_SIDEBAR..=most);
        let sidebar = sidebar.show(ui, |ui| {
            self.sidebar.show(ui, &mut self.model, actions);
        });
        self.model.settings.sidebar_width = sidebar.response.rect.width().round();
    }

    fn draw_view(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        match self.model.settings.view {
            View::Edit => {
                edit::show(ui, &mut self.model, actions);
                self.remember_focus(ui);
            }
            View::Split | View::Inline => {
                if !show_if_empty(ui, &self.model, actions) {
                    self.diff.show(ui, &self.model, actions);
                }
            }
            View::Table => {
                if !show_if_empty(ui, &self.model, actions) {
                    self.table.show(ui, &self.model, actions);
                }
            }
            View::Many => self.many.show(ui, &self.model, actions),
            View::Large => self.large.show(ui, &mut self.model, actions),
        }
    }

    fn remember_focus(&mut self, ui: &Ui) {
        let focused = ui.memory(|m| m.focused());
        for side in Side::BOTH {
            if focused == Some(edit::editor_id(side)) {
                self.focused_side = side;
            }
        }
    }

    fn save_settings(&mut self, ctx: &Context) {
        // Not while something is dragged or typed.
        if ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let Some(file) = &mut self.settings_file else {
            return;
        };
        if let Err(error) = file.save(&self.model.settings) {
            let message = format!("The settings could not be saved: {error}");
            self.toasts.show(message);
        }
    }

    /// Lets an automatic test see that the window opened and compared.
    fn write_smoke_file(&self) {
        let (Some(path), Some(session)) = (&self.smoke_file, self.model.session()) else {
            return;
        };
        use diffract_core::ChangeKind::{Added, Modified, Removed};
        let counts = &session.counts;
        let summary = serde_json::json!({
            "ok": true,
            "summary": {
                "added": counts.get(Added),
                "removed": counts.get(Removed),
                "modified": counts.get(Modified),
                "total": counts.total(),
            },
        });
        if let Err(error) = std::fs::write(path, summary.to_string()) {
            log::error!("could not write {}: {error}", path.display());
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        let ctx = ui.ctx().clone();
        let mut actions = Vec::new();
        self.receive(&ctx, frame);
        self.handle_close(&ctx);
        if self.closing != Closing::Asking {
            self.handle_shortcuts(&ctx, &mut actions);
        }
        self.draw(ui, frame, &mut actions);
        if !actions.is_empty() {
            // Show what they change right away.
            ctx.request_repaint();
        }
        for action in actions {
            self.apply(&ctx, frame, action);
        }
        self.save_settings(&ctx);
        self.keep_copies(&ctx);
    }

    fn on_exit(&mut self) {
        if let Some(recovery) = &mut self.recovery {
            recovery.end();
        }
    }

    fn clear_color(&self, visuals: &eframe::egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }
}

/// A light that runs along the top edge while something takes long.
fn paint_activity(ui: &Ui, stage: Rect) {
    let color: Color32 = Palette::of_theme(ui.ctx().theme()).accent;
    let turn = (ui.input(|i| i.time) / 1.2).fract() as f32;
    let width = stage.width() * 0.3;
    let left = stage.left() - width + turn * (stage.width() + width);
    let light = Rect::from_min_size(pos2(left, stage.top()), vec2(width, 2.0));
    ui.painter_at(stage).rect_filled(light, 0.0, color);
    ui.ctx().request_repaint();
}
