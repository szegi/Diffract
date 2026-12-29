//! Work on a background thread whose result the interface picks up later.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use eframe::egui::Context;

pub struct Task<T>(Receiver<T>);

pub enum Poll<T> {
    Running,
    Done(T),
    /// The work panicked.
    Failed,
}

impl<T: Send + 'static> Task<T> {
    pub fn spawn(ctx: &Context, work: impl FnOnce() -> T + Send + 'static) -> Task<T> {
        let (send, receive) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Wakes the interface even when the work panics. (Locals are
            // dropped last to first, so `send` is closed by then.)
            let _wake = Wake(ctx);
            let send = send;
            // The receiver is gone when the result is no longer wanted.
            let _ = send.send(work());
        });
        Task(receive)
    }

    pub fn poll(&self) -> Poll<T> {
        match self.0.try_recv() {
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
