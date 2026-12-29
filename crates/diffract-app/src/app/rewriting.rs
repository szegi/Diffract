//! Formatting, minifying and sorting a document in the background.

use diffract_core::{transform, with_big_stack, Side, Transform};
use eframe::egui::Context;

use super::comparing::{now, Pause, UNNOTICED_SECONDS};
use super::App;
use crate::editor::{Rewrite, TextState};
use crate::task::{Poll, Task};

/// `None` when the text is like that already.
type Finished = Result<Option<Rewrite>, String>;

#[derive(Default)]
pub struct Rewriter(Vec<Running>);

struct Running {
    task: Task<Finished>,
    /// The text it started with. This also finds the document again after the
    /// two were swapped.
    text: TextState,
    side: Side,
    how: Transform,
    started: f64,
}

impl Rewriter {
    fn poll(&mut self) -> Vec<(Running, Finished)> {
        let mut finished = Vec::new();
        for running in std::mem::take(&mut self.0) {
            match running.task.poll() {
                Poll::Running => self.0.push(running),
                Poll::Done(result) => finished.push((running, result)),
                Poll::Failed => {
                    let message = "The document could not be rewritten".into();
                    finished.push((running, Err(message)));
                }
            }
        }
        finished
    }

    fn is_working_on(&self, text: TextState) -> bool {
        self.0.iter().any(|running| running.text == text)
    }

    /// It is taking long enough to say so.
    pub fn is_busy(&self, ctx: &Context) -> bool {
        let is_noticed = |r: &Running| now(ctx) - r.started >= UNNOTICED_SECONDS;
        self.0.iter().any(is_noticed)
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.0.is_empty()
    }
}

impl App {
    pub(super) fn rewrite(&mut self, ctx: &Context, side: Side, how: Transform) {
        let document = &mut self.model.documents[side];
        if document.is_blank() {
            return;
        }
        let state = document.editor.keep_state();
        if self.rewriter.is_working_on(state) {
            let message = format!("{} is still being rewritten", side.name());
            self.toasts.show(message);
            return;
        }
        let text = document.text().to_string();
        let options = self.model.settings.options.to_core(&Default::default());
        let task = Task::spawn(ctx, move || {
            let changed = with_big_stack(|| transform(&text, how, &options))?;
            let changed = changed
                .map_err(|error| format!("{} isn't valid JSON: {}", side.name(), error.message))?;
            Ok((changed != text).then(|| Rewrite::new(changed)))
        });
        self.rewriter.0.push(Running {
            task,
            text: state,
            side,
            how,
            started: now(ctx),
        });
        ctx.request_repaint_after_secs(UNNOTICED_SECONDS as f32);
    }

    pub(super) fn receive_rewrites(&mut self, ctx: &Context) {
        for (running, finished) in self.rewriter.poll() {
            self.finish_rewrite(ctx, &running, finished);
        }
    }

    fn finish_rewrite(&mut self, ctx: &Context, running: &Running, finished: Finished) {
        let rewrite = match finished {
            Ok(rewrite) => rewrite,
            Err(error) => {
                self.toasts.show(error);
                return;
            }
        };
        let documents = &self.model.documents;
        let is_same = |side: &Side| documents[*side].editor.state() == running.text;
        let Some(side) = Side::BOTH.into_iter().find(is_same) else {
            let name = running.side.name();
            let message = format!("{name} changed in the meantime, so it was not rewritten");
            self.toasts.show(message);
            return;
        };
        if let Some(rewrite) = rewrite {
            // One step of the editor's own undo.
            self.model.documents[side].editor.rewrite(rewrite);
            self.forget_before(side);
            self.compare(ctx, Pause::None);
        }
        if running.how == Transform::Sort {
            self.toasts.show(format!("{} sorted", side.name()));
        }
    }
}
