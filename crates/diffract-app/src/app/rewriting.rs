//! Formatting, minifying and sorting a document in the background.

use diffract_core::{has_comments, transform, with_big_stack, Side, Transform};
use eframe::egui::Context;

use super::comparing::Pause;
use super::App;
use crate::editor::{Rewrite, TextState};
use crate::task::{Poll, Task};

/// `None` when the text is like that already.
type Finished = Result<Option<Rewritten>, String>;

struct Rewritten {
    text: Rewrite,
    /// The comments are gone: they are no part of the data.
    lost_comments: bool,
}

#[derive(Default)]
pub struct Rewriter(Vec<Running>);

struct Running {
    task: Task<Finished>,
    /// The text it started with. This also finds the document again after the
    /// two were swapped.
    text: TextState,
    side: Side,
    how: Transform,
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
        self.0.iter().any(|running| running.task.is_noticed(ctx))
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
            let mut changed = changed
                .map_err(|error| format!("{} isn't valid JSON: {}", side.name(), error.message))?;
            if text.ends_with('\n') {
                changed.push('\n');
            }
            Ok((changed != text).then(|| Rewritten {
                text: Rewrite::new(changed),
                lost_comments: options.lenient && has_comments(&text),
            }))
        });
        self.rewriter.0.push(Running {
            task,
            text: state,
            side,
            how,
        });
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
        let lost_comments = rewrite.as_ref().is_some_and(|r| r.lost_comments);
        if let Some(rewrite) = rewrite {
            // One step of the editor's own undo.
            self.model.documents[side].editor.rewrite(rewrite.text);
            self.check_undo_offer();
            self.compare(ctx, Pause::None);
        }
        let done = match running.how {
            Transform::Format => "formatted",
            Transform::Minify => "minified",
            Transform::Sort => "sorted",
        };
        let message = format!("{} {done}", side.name());
        if lost_comments {
            let message = format!(
                "{message} without its comments. Press Ctrl+Z in the editor to bring them back"
            );
            self.toasts.show(message);
        } else if running.how == Transform::Sort {
            self.toasts.show(message);
        }
    }
}
