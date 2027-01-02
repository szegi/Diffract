//! What a large-file comparison found.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::reader::{Loc, Reader};
use super::work_dir::WorkDir;
use super::Format;
use crate::diff::{ChangeKind, Options};
use crate::side::{Side, Sides};
use crate::transform::{transform, Transform};

/// Also owns the temporary folder with the report: both are gone once this
/// is dropped.
pub struct Outcome {
    pub files: Sides<FileSummary>,
    /// The field records were matched by; empty for "by position".
    pub key: String,
    pub counts: Counts,
    /// Fields that differ, most frequent first.
    pub fields: Vec<FieldCount>,
    /// Some of the records that differ; the report has all of them.
    pub samples: Vec<Sample>,
    pub pattern_errors: Vec<String>,
    pub elapsed: Duration,
    pub(super) work: WorkDir,
}

#[derive(Debug, Clone)]
pub struct FileSummary {
    pub path: PathBuf,
    pub format: Format,
    pub bytes: u64,
    pub records: u64,
    /// Records that are not valid JSON and were skipped.
    pub invalid: u64,
    pub first_error: Option<String>,
    /// The file is malformed around its records.
    pub problem: Option<String>,
    /// Records without the key field.
    pub no_key: u64,
    /// Records that share a key with an earlier one.
    pub duplicates: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub same: u64,
    pub changed: u64,
    pub added: u64,
    pub removed: u64,
}

impl Counts {
    pub fn differences(&self) -> u64 {
        self.changed + self.added + self.removed
    }

    pub fn get(&self, status: RecordStatus) -> u64 {
        match status {
            RecordStatus::Changed => self.changed,
            RecordStatus::Added => self.added,
            RecordStatus::Removed => self.removed,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldCount {
    pub kind: ChangeKind,
    pub path: String,
    pub count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordStatus {
    Changed,
    Added,
    Removed,
}

impl RecordStatus {
    pub const ALL: [RecordStatus; 3] = [
        RecordStatus::Changed,
        RecordStatus::Added,
        RecordStatus::Removed,
    ];

    /// The word used in the report file.
    pub fn word(self) -> &'static str {
        match self {
            RecordStatus::Changed => "changed",
            RecordStatus::Added => "added",
            RecordStatus::Removed => "removed",
        }
    }
}

/// A record that differs.
pub struct Sample {
    pub key: String,
    pub status: RecordStatus,
    pub records: Sides<Option<Loc>>,
    /// The first few changes in it.
    pub changes: Vec<SampleChange>,
    pub change_count: usize,
}

pub struct SampleChange {
    pub kind: ChangeKind,
    pub path: String,
    pub old: Option<String>,
    pub new: Option<String>,
    pub delta: Option<String>,
}

impl Outcome {
    /// One JSON object per line for every record that differs.
    pub fn report(&self) -> PathBuf {
        self.work.report()
    }

    /// Both records of a sample, formatted. `None` on the side without one.
    pub fn records(&self, sample: &Sample, indent: usize) -> Result<Sides<Option<String>>, String> {
        let read = |side: Side| match sample.records[side] {
            Some(loc) => read_formatted(&self.files[side].path, loc, indent).map(Some),
            None => Ok(None),
        };
        Ok(Sides::new(read(Side::Left)?, read(Side::Right)?))
    }
}

fn read_formatted(path: &Path, loc: Loc, indent: usize) -> Result<String, String> {
    let mut reader = Reader::open(path).map_err(|e| e.to_string())?;
    let raw = reader.text(loc).map_err(|e| e.to_string())?;
    let opts = Options {
        display: crate::Display {
            indent,
            ..Default::default()
        },
        lenient: true,
        ..Options::default()
    };
    Ok(transform(raw, Transform::Format, &opts).unwrap_or_else(|_| raw.trim().to_string()))
}
