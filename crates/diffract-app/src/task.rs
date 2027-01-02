//! Work on a background thread whose result the interface picks up later.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use eframe::egui::Context;

/// Work faster than this shows no activity.
const UNNOTICED_SECONDS: f64 = 0.25;

pub struct Task<T> {
    result: Receiver<T>,
    /// In the interface's time.
    started: f64,
}

pub enum Poll<T> {
    Running,
    Done(T),
    /// The work panicked.
    Failed,
}

impl<T: Send + 'static> Task<T> {
    pub fn spawn(ctx: &Context, work: impl FnOnce() -> T + Send + 'static) -> Task<T> {
        let (send, receive) = mpsc::channel();
        let wake = Wake(ctx.clone());
        std::thread::spawn(move || {
            // Wakes the interface even when the work panics. (Locals are
            // dropped last to first, so `send` is closed by then.)
            let _wake = wake;
            let send = send;
            // The receiver is gone when the result is no longer wanted.
            let _ = send.send(work());
        });
        ctx.request_repaint_after_secs(UNNOTICED_SECONDS as f32);
        Task {
            result: receive,
            started: ctx.input(|i| i.time),
        }
    }

    /// It is taking long enough to say so.
    pub fn is_noticed(&self, ctx: &Context) -> bool {
        ctx.input(|i| i.time) - self.started >= UNNOTICED_SECONDS
    }

    /// Wait for the end, whatever the result.
    pub fn wait(self) {
        let _ = self.result.recv();
    }

    pub fn poll(&self) -> Poll<T> {
        match self.result.try_recv() {
            Ok(result) => Poll::Done(result),
            Err(TryRecvError::Empty) => Poll::Running,
            Err(TryRecvError::Disconnected) => Poll::Failed,
        }
    }
}

struct Wake(Context);

impl Drop for Wake {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}
