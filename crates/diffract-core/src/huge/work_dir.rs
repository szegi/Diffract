//! The temporary folder of one comparison.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DIR_PREFIX: &str = "diffract-large-";

const RUN_EXTENSION: &str = "run";

/// Deletes the folder and everything in it when dropped.
pub(super) struct WorkDir {
    path: PathBuf,
}

impl WorkDir {
    /// The folder holds data from both files, so only the user may read it.
    pub(super) fn create(path: &Path) -> io::Result<WorkDir> {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(path)?;
        Ok(WorkDir {
            path: path.to_path_buf(),
        })
    }

    pub(super) fn report(&self) -> PathBuf {
        self.path.join("report.ndjson")
    }

    pub(super) fn run_file(&self, side: &str, number: usize) -> PathBuf {
        self.path.join(format!("{side}-{number}.{RUN_EXTENSION}"))
    }

    pub(super) fn remove_run_files(&self) {
        let Ok(entries) = std::fs::read_dir(&self.path) else {
            return;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.extension().is_some_and(|x| x == RUN_EXTENSION) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub(super) fn unused_path() -> PathBuf {
    // The clock alone is too coarse to tell two comparisons apart.
    static CREATED: AtomicU32 = AtomicU32::new(0);
    let number = CREATED.fetch_add(1, Ordering::Relaxed);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let process = std::process::id();
    std::env::temp_dir().join(format!("{DIR_PREFIX}{process}-{stamp}-{number}"))
}

/// Remove working folders left behind by a crash, once they are a week old.
pub(super) fn sweep_old() {
    const WEEK: Duration = Duration::from_secs(7 * 86_400);
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for e in entries.flatten() {
        let ours = e.file_name().to_string_lossy().starts_with(DIR_PREFIX);
        let is_dir = || e.file_type().is_ok_and(|t| t.is_dir());
        let is_old = || {
            let modified = e.metadata().and_then(|m| m.modified()).ok();
            let age = modified.and_then(|t| t.elapsed().ok());
            age.is_some_and(|age| age > WEEK)
        };
        if ours && is_dir() && is_old() {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}
