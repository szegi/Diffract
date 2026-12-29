use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::Error;
use crate::side::Sides;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Reading both files.
    Indexing,
    /// Matching records by key.
    Comparing,
}

/// How far a running comparison is, readable from any thread.
#[derive(Default)]
pub struct Progress {
    pub files: Sides<FileProgress>,
    comparing: AtomicBool,
    keys_joined: AtomicU64,
    cancelled: AtomicBool,
}

#[derive(Default)]
pub struct FileProgress {
    bytes_read: AtomicU64,
    bytes: AtomicU64,
    records: AtomicU64,
}

impl Progress {
    pub fn phase(&self) -> Phase {
        if self.comparing.load(Ordering::Relaxed) {
            Phase::Comparing
        } else {
            Phase::Indexing
        }
    }

    pub fn keys_joined(&self) -> u64 {
        self.keys_joined.load(Ordering::Relaxed)
    }

    /// Ask the comparison to stop.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub(super) fn check_cancelled(&self) -> Result<(), Error> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    pub(super) fn start_comparing(&self) {
        self.comparing.store(true, Ordering::Relaxed);
    }

    pub(super) fn set_keys_joined(&self, n: u64) {
        self.keys_joined.store(n, Ordering::Relaxed);
    }
}

impl FileProgress {
    pub fn bytes_read(&self) -> u64 {
        self.bytes_read.load(Ordering::Relaxed)
    }

    /// Size of the file; 0 until it is opened.
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    pub fn records(&self) -> u64 {
        self.records.load(Ordering::Relaxed)
    }

    pub(super) fn set_bytes(&self, n: u64) {
        self.bytes.store(n, Ordering::Relaxed);
    }

    pub(super) fn set_read(&self, bytes: u64, records: u64) {
        self.bytes_read.store(bytes, Ordering::Relaxed);
        self.records.store(records, Ordering::Relaxed);
    }
}
