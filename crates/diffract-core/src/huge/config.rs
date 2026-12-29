use std::path::PathBuf;

use super::work_dir;
use crate::diff::Options;
use crate::side::Sides;

/// Index entries per in-memory batch before it is sorted and spilled.
pub const DEFAULT_BATCH: usize = 400_000;

pub struct Config {
    pub files: Sides<PathBuf>,
    /// Dotted field to match records by; empty means by position.
    pub key: String,
    pub opts: Options,
    /// Working folder for run files and the report. It is created for the
    /// comparison and deleted together with its [`super::Outcome`].
    pub work_dir: PathBuf,
    pub batch: usize,
    pub max_samples: usize,
}

impl Config {
    pub fn new(files: Sides<PathBuf>, key: &str, opts: Options) -> Config {
        Config {
            files,
            key: key.trim().to_string(),
            opts,
            work_dir: work_dir::unused_path(),
            batch: DEFAULT_BATCH,
            max_samples: 5_000,
        }
    }
}
