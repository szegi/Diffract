//! The sparse index of rows, and the thread that makes it.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::rows::{first_row, LOOKAHEAD};

/// The start of a row is kept about every this many bytes.
const STRIDE: u64 = 256 << 10;

const BLOCK: usize = 4 << 20;

/// The start of a row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Mark {
    pub offset: u64,
    pub row: u64,
    /// Counted from 0.
    pub line: u64,
    /// The row continues a long line.
    pub in_long: bool,
}

/// How much of a file is known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extent {
    pub rows: u64,
    pub lines: u64,
    pub bytes_read: u64,
    pub is_complete: bool,
    /// Why reading stopped early.
    pub error: Option<String>,
}

pub(crate) struct Index {
    state: Mutex<State>,
    stopped: AtomicBool,
}

struct State {
    marks: Vec<Mark>,
    extent: Extent,
}

impl Index {
    pub(crate) fn new(first: Mark) -> Index {
        Index {
            state: Mutex::new(State {
                marks: vec![first],
                extent: Extent::default(),
            }),
            stopped: AtomicBool::new(false),
        }
    }

    pub(crate) fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub(crate) fn extent(&self) -> Extent {
        self.lock().extent.clone()
    }

    /// The last known row start for which `is_before` holds. Marks are in
    /// file order, and the first one is taken when none fits.
    pub(crate) fn mark_before(&self, is_before: impl Fn(&Mark) -> bool) -> Mark {
        let state = self.lock();
        let after = state.marks.partition_point(is_before);
        state.marks[after.saturating_sub(1)]
    }

    /// Read the whole file and note where rows begin.
    pub(crate) fn build(&self, file: &mut File, start: Mark) {
        let result = self.scan(file, start);
        let mut state = self.lock();
        match result {
            Ok(()) => state.extent.is_complete = true,
            Err(error) => state.extent.error = Some(error.to_string()),
        }
    }

    fn scan(&self, file: &mut File, start: Mark) -> io::Result<()> {
        file.seek(SeekFrom::Start(start.offset))?;
        let mut buffer = Vec::with_capacity(BLOCK + LOOKAHEAD);
        let mut next = start;
        let mut last_mark = start.offset;
        loop {
            if self.stopped.load(Ordering::Relaxed) {
                return Err(io::Error::other("stopped"));
            }
            let read = file.take(BLOCK as u64).read_to_end(&mut buffer)?;
            let is_end = read == 0;
            let mut marks = Vec::new();
            let mut at = 0;
            while at < buffer.len() && (is_end || buffer.len() - at >= LOOKAHEAD) {
                if next.offset - last_mark >= STRIDE {
                    marks.push(next);
                    last_mark = next.offset;
                }
                let cut = first_row(&buffer[at..], next.in_long);
                at += cut.length;
                next = next.after(cut.length, cut.is_cut);
            }
            buffer.drain(..at);
            let mut state = self.lock();
            state.marks.append(&mut marks);
            state.extent.rows = next.row;
            state.extent.lines = next.line + u64::from(next.in_long);
            state.extent.bytes_read = next.offset;
            if is_end {
                return Ok(());
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // The state is whole between any two statements that change it.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Mark {
    /// The start of the next row.
    pub(crate) fn after(self, length: usize, is_cut: bool) -> Mark {
        Mark {
            offset: self.offset + length as u64,
            row: self.row + 1,
            line: self.line + u64::from(!is_cut),
            in_long: is_cut,
        }
    }
}
