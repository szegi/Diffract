//! Comparing record files that are too large to load.

mod form;
mod results;
mod viewer;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use diffract_core::huge::{self, file_info, Config, FileInfo, Job, Outcome, RecordStatus};
use diffract_core::{Side, Sides};
use eframe::egui::{vec2, Context, Rect, ScrollArea, Ui, UiBuilder};

use crate::app::Action;
use crate::model::Model;
use viewer::{compared_files, Viewer};

/// How many records are listed at first, and with every "Show more".
const FIRST_RECORDS: usize = 300;
const MORE_RECORDS: usize = 500;

#[derive(Default)]
pub struct LargeView {
    files: Sides<FileChoice>,
    run: Run,
    results: ResultList,
    viewer: Viewer,
    is_viewing: bool,
}

#[derive(Default)]
struct FileChoice {
    /// What the path field holds.
    typed: String,
    info: Option<Result<FileInfo, String>>,
}

#[derive(Default)]
enum Run {
    #[default]
    Idle,
    Running {
        job: Job,
        started: Instant,
    },
    Done(Arc<Outcome>),
    Failed(String),
}

/// What the list of records shows.
struct ResultList {
    status: Option<RecordStatus>,
    search: String,
    limit: usize,
}

impl Default for ResultList {
    fn default() -> ResultList {
        ResultList {
            status: None,
            search: String::new(),
            limit: FIRST_RECORDS,
        }
    }
}

impl LargeView {
    pub fn set_file(&mut self, side: Side, path: &Path) {
        self.files[side] = FileChoice {
            typed: path.display().to_string(),
            info: Some(file_info(path)),
        };
    }

    pub fn outcome(&self) -> Option<&Arc<Outcome>> {
        match &self.run {
            Run::Done(outcome) => Some(outcome),
            _ => None,
        }
    }

    pub fn start(&mut self, ctx: &Context, model: &Model) -> Result<(), String> {
        for side in Side::BOTH {
            self.files[side].check();
        }
        let path = |side: Side| match &self.files[side].info {
            Some(Ok(info)) => Some(info.path.clone()),
            _ => None,
        };
        let (Some(left), Some(right)) = (path(Side::Left), path(Side::Right)) else {
            return Err("Choose both files first".into());
        };
        let options = model.settings.options.to_core(&Default::default());
        let config = Config::new(Sides::new(left, right), &model.settings.record_key, options);
        // Drops the previous result first, and its temporary files with it.
        self.run = Run::Idle;
        self.results = ResultList::default();
        let ctx = ctx.clone();
        self.run = match Job::start(config, move || ctx.request_repaint()) {
            Ok(job) => Run::Running {
                job,
                started: Instant::now(),
            },
            Err(error) => Run::Failed(error),
        };
        Ok(())
    }

    /// Read the chosen files, starting at one of them.
    pub fn view_files(&mut self, ctx: &Context, side: Side) -> Result<(), String> {
        let paths = Sides::from_fn(|side: Side| {
            self.files[side].check();
            let info = self.files[side].info.as_ref()?.as_ref().ok()?;
            Some(info.path.clone())
        });
        let opened = self.viewer.open(ctx, paths, side);
        self.is_viewing = !self.viewer.is_empty();
        opened
    }

    /// Point out a listed record in both files.
    pub fn view_record(&mut self, ctx: &Context, index: usize) -> Result<(), String> {
        let Run::Done(outcome) = &self.run else {
            return Ok(());
        };
        let Some(sample) = outcome.samples.get(index) else {
            return Ok(());
        };
        let side = match sample.status {
            RecordStatus::Added => Side::Right,
            RecordStatus::Changed | RecordStatus::Removed => Side::Left,
        };
        let opened = self.viewer.open(ctx, compared_files(outcome), side);
        self.viewer.show_record(index, sample);
        self.is_viewing = !self.viewer.is_empty();
        opened
    }

    pub fn close_viewer(&mut self) {
        self.is_viewing = false;
    }

    pub fn is_viewing(&self) -> bool {
        self.is_viewing
    }

    pub fn focus_search(&mut self) {
        self.viewer.focus_search();
    }

    pub fn cancel(&self) {
        if let Run::Running { job, .. } = &self.run {
            job.progress().cancel();
        }
    }

    #[cfg(test)]
    pub fn is_running(&self) -> bool {
        matches!(self.run, Run::Running { .. })
    }

    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.is_running() || (self.is_viewing && self.viewer.is_busy())
    }

    #[cfg(test)]
    pub fn viewer(&mut self) -> &mut Viewer {
        &mut self.viewer
    }

    fn update(&mut self) {
        let Run::Running { job, .. } = &self.run else {
            return;
        };
        self.run = match job.poll() {
            None => return,
            Some(Ok(outcome)) => Run::Done(Arc::new(outcome)),
            Some(Err(huge::Error::Cancelled)) => {
                Run::Failed("The comparison was cancelled.".into())
            }
            Some(Err(huge::Error::Failed(message))) => Run::Failed(message),
        };
    }

    pub fn show(&mut self, ui: &mut Ui, model: &mut Model, actions: &mut Vec<Action>) {
        self.update();
        if self.is_viewing {
            self.viewer.show(ui, actions);
            return;
        }
        const WIDEST: f32 = 1180.0;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let room = ui.available_rect_before_wrap().shrink2(vec2(24.0, 20.0));
            let width = room.width().min(WIDEST);
            let left = room.center().x - width / 2.0;
            let page = Rect::from_x_y_ranges(left..=left + width, room.y_range());
            ui.scope_builder(UiBuilder::new().max_rect(page), |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                self.show_files(ui, actions);
                self.show_controls(ui, model, actions);
                match &self.run {
                    Run::Idle => {}
                    Run::Running { job, started } => {
                        form::show_progress(ui, job.progress(), *started);
                    }
                    Run::Failed(error) => form::show_error(ui, error),
                    Run::Done(outcome) => self.results.show(ui, outcome, actions),
                }
                ui.add_space(20.0);
            });
        });
    }
}

impl FileChoice {
    /// Look the file up if the path was typed.
    fn check(&mut self) {
        let typed = self.typed.trim();
        if typed.is_empty() {
            self.info = None;
            return;
        }
        let path = PathBuf::from(typed);
        let is_known = matches!(&self.info, Some(Ok(info)) if info.path == path);
        if !is_known {
            self.info = Some(file_info(&path));
        }
    }
}
