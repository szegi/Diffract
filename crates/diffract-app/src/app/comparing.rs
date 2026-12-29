//! Comparing in the background whenever the documents or options change.

use std::sync::Arc;

use diffract_core::{with_big_stack, Options, Side};
use eframe::egui::Context;

use crate::model::{Comparison, Model};
use crate::task::{Poll, Task};

/// Comparisons faster than this show no activity.
pub(super) const UNNOTICED_SECONDS: f64 = 0.25;

/// How long to wait for more input before comparing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pause {
    None,
    /// Somebody types in a document. Larger ones wait longer.
    Editing,
    /// Somebody types in an option.
    Typing,
}

type Finished = Result<Arc<Comparison>, String>;

#[derive(Default)]
pub struct Comparer {
    /// When to start the next comparison.
    due: Option<f64>,
    running: Option<Running>,
}

struct Running {
    task: Task<Finished>,
    started: f64,
}

impl Comparer {
    /// Compare soon. Asking again before that starts the wait over.
    pub fn schedule(&mut self, ctx: &Context, model: &Model, pause: Pause) {
        let seconds = match pause {
            Pause::None => 0.0,
            Pause::Typing => 0.35,
            Pause::Editing => {
                let size = |side: Side| model.documents[side].text().len();
                match size(Side::Left) + size(Side::Right) {
                    size if size > 4_000_000 => 0.9,
                    size if size > 500_000 => 0.45,
                    _ => 0.22,
                }
            }
        };
        self.due = Some(now(ctx) + seconds);
        ctx.request_repaint_after_secs(seconds as f32);
    }

    /// Returns a comparison when one has finished and nothing changed since
    /// it started. One runs at a time.
    pub fn update(&mut self, ctx: &Context, model: &Model) -> Option<Finished> {
        let mut finished = None;
        if let Some(running) = &self.running {
            finished = match running.task.poll() {
                Poll::Running => return None,
                Poll::Done(result) => Some(result),
                Poll::Failed => Some(Err("it stopped unexpectedly".into())),
            };
            self.running = None;
        }
        let Some(due) = self.due else {
            return finished;
        };
        let now = now(ctx);
        if now < due {
            ctx.request_repaint_after_secs((due - now) as f32);
            return None;
        }
        self.due = None;
        let text = |side: Side| model.documents[side].text().to_string();
        let (left, right) = (text(Side::Left), text(Side::Right));
        let options = model.settings.options.to_core(&model.field_filter());
        self.running = Some(Running {
            task: Task::spawn(ctx, move || run(&left, &right, &options)),
            started: now,
        });
        ctx.request_repaint_after_secs(UNNOTICED_SECONDS as f32);
        None
    }

    /// A comparison is taking long enough to say so.
    pub fn is_busy(&self, ctx: &Context) -> bool {
        let running = self.running.as_ref();
        running.is_some_and(|r| now(ctx) - r.started >= UNNOTICED_SECONDS)
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.due.is_none() && self.running.is_none()
    }
}

fn run(left: &str, right: &str, options: &Options) -> Finished {
    with_big_stack(|| Comparison::run(left, right, options))
}

pub(super) fn now(ctx: &Context) -> f64 {
    ctx.input(|i| i.time)
}
