//! Running a comparison in the background.

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

use super::{run, work_dir, Config, Error, Outcome, Progress};
use crate::side::Side;

/// Records may be nested deeply, and comparing them recurses.
const STACK: usize = 128 << 20;

/// A comparison on its own thread. Dropping it stops the comparison.
pub struct Job {
    progress: Arc<Progress>,
    result: mpsc::Receiver<Result<Outcome, Error>>,
    thread: Option<JoinHandle<()>>,
}

impl Job {
    /// `on_done` is called on the comparison's thread once there is a result.
    pub fn start(cfg: Config, on_done: impl FnOnce() + Send + 'static) -> Result<Job, String> {
        for side in Side::BOTH {
            if !cfg.files[side].is_file() {
                return Err(format!("File not found: {}", cfg.files[side].display()));
            }
        }
        let progress = Arc::new(Progress::default());
        let (send, result) = mpsc::channel();
        let shared = progress.clone();
        let thread = std::thread::Builder::new()
            .name("diffract-large".into())
            .stack_size(STACK)
            .spawn(move || {
                work_dir::sweep_old();
                let compare = std::panic::AssertUnwindSafe(|| run(&cfg, &shared));
                let result = std::panic::catch_unwind(compare).unwrap_or_else(|_| {
                    Err(Error::Failed("The comparison failed unexpectedly".into()))
                });
                // Nobody listens any more when the job was dropped.
                let _ = send.send(result);
                on_done();
            })
            .map_err(|e| e.to_string())?;
        Ok(Job {
            progress,
            result,
            thread: Some(thread),
        })
    }

    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    /// The result, once: `None` while the comparison runs.
    pub fn poll(&self) -> Option<Result<Outcome, Error>> {
        self.result.try_recv().ok()
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.progress.cancel();
        // Wait, so that the working folder is gone when the app exits.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
}

pub fn file_info(path: &Path) -> Result<FileInfo, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is a folder", path.display()));
    }
    let name = path.file_name().unwrap_or_default();
    Ok(FileInfo {
        path: path.to_path_buf(),
        name: name.to_string_lossy().into_owned(),
        size: meta.len(),
    })
}
