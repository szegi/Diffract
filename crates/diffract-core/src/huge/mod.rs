//! Large-file mode: compare two record files (NDJSON, or one big top-level
//! JSON array) by a key, without holding either file in memory.
//!
//! 1. Each file is read once. For every record we keep only its key, where it
//!    is in the file, and a fingerprint (a hash that follows the comparison
//!    options). These index entries are sorted in memory-sized batches and
//!    spilled to temporary "run" files.
//! 2. The runs of both files are merged in key order and joined. Records
//!    whose fingerprints match are equal. The rest are read back from the
//!    original files and compared field by field.
//!
//! Memory use is bounded by the batch size and the largest single record,
//! not by the file size.

mod config;
mod index;
mod job;
mod join;
mod key;
mod outcome;
mod progress;
mod reader;
mod run;
mod runs;
mod samples;
mod scan;
#[cfg(test)]
mod tests;
mod work_dir;

pub use config::{Config, DEFAULT_BATCH};
pub use job::{file_info, FileInfo, Job};
pub use outcome::{Counts, FieldCount, FileSummary, Outcome, RecordStatus, Sample, SampleChange};
pub use progress::{FileProgress, Phase, Progress};
pub use reader::Loc;
pub use run::run;
pub use scan::Format;

/// Why a comparison has no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    Failed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Cancelled => f.write_str("The comparison was cancelled"),
            Error::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Failed(e.to_string())
    }
}
