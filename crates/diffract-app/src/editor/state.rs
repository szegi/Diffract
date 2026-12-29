use std::sync::atomic::{AtomicU64, Ordering};

/// Names one state of one text. Every edit leads to a new one, and undo
/// returns to the earlier one. No two texts share a state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextState(u64);

impl TextState {
    pub(super) fn new() -> TextState {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        TextState(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}
