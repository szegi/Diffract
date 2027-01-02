//! File dialogs, reading and writing, all away from the interface.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use diffract_core::{decode_text, Side};
use eframe::egui::Context;
use eframe::Frame;
use rfd::AsyncFileDialog;

use super::recovery::Lost;
use crate::editor::TextState;
use crate::model::{Content, Source};
use crate::replace::replace_file;
use crate::task::{Poll, Task};

/// Larger files are not loaded: together with their comparison they would
/// take about 20 times their size in memory.
const MOST_LOADED: u64 = 50 << 20;

pub type ReadFile = Result<Loaded, String>;

pub enum Loaded {
    Text(Content),
    /// Too large to load; only for the large-file view.
    TooLarge(PathBuf),
}

/// Something that was read, picked or written.
pub enum FileEvent {
    Opened(Side, ReadFile),
    /// Files given on the command line.
    Started(Vec<ReadFile>),
    Dropped(Side, Vec<ReadFile>),
    Targets(Vec<ReadFile>),
    LargePicked(Side, PathBuf),
    /// Written to this path.
    Saved(Saved, PathBuf),
    SaveCancelled,
    /// Documents that a crash left behind.
    FoundLost(Box<Lost>),
    /// Holds the message to show.
    Failed(String),
    Cancelled,
}

pub struct Saved {
    pub message: String,
    /// The document's text that is in the file now. Not for exports.
    pub state: Option<TextState>,
}

#[derive(Default)]
pub struct FileTasks(Vec<FileTask>);

struct FileTask {
    task: Task<FileEvent>,
    stage: Arc<Stage>,
}

/// How far the work is. Before, a dialog may be open.
#[derive(Default)]
struct Stage {
    is_reading: AtomicBool,
    is_writing: AtomicBool,
}

impl Saved {
    pub fn export(message: impl Into<String>) -> Saved {
        Saved {
            message: message.into(),
            state: None,
        }
    }
}

impl FileTasks {
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.0.is_empty()
    }

    /// Writes until the sender is gone.
    #[cfg(test)]
    pub fn hold(&mut self, ctx: &Context) -> std::sync::mpsc::Sender<()> {
        let (sender, receiver) = std::sync::mpsc::channel();
        self.start(ctx, move |_| {
            let _ = receiver.recv();
            FileEvent::Cancelled
        });
        let stage = self.0.last().map(|file| &file.stage);
        stage.inspect(|stage| stage.is_writing.store(true, Ordering::Relaxed));
        sender
    }

    /// A file would not be saved if the program ended now, or its result is
    /// not known yet.
    pub fn is_writing(&self) -> bool {
        let mut tasks = self.0.iter();
        tasks.any(|file| file.stage.is_writing.load(Ordering::Relaxed))
    }

    pub fn is_reading(&self) -> bool {
        let mut tasks = self.0.iter();
        tasks.any(|file| file.stage.is_reading.load(Ordering::Relaxed))
    }

    fn start(&mut self, ctx: &Context, work: impl FnOnce(&Stage) -> FileEvent + Send + 'static) {
        let stage = Arc::new(Stage::default());
        let shared = Arc::clone(&stage);
        self.0.push(FileTask {
            task: Task::spawn(ctx, move || work(&shared)),
            stage,
        });
    }

    pub fn poll(&mut self) -> Vec<FileEvent> {
        let mut events = Vec::new();
        self.0.retain(|file| match file.task.poll() {
            Poll::Running => true,
            Poll::Done(event) => {
                events.push(event);
                false
            }
            Poll::Failed => {
                let message = "The file operation stopped unexpectedly";
                events.push(FileEvent::Failed(message.into()));
                false
            }
        });
        events
    }

    /// Look for something on the disk.
    pub fn look(&mut self, ctx: &Context, work: impl FnOnce() -> FileEvent + Send + 'static) {
        self.start(ctx, move |_| work());
    }

    pub fn read(
        &mut self,
        ctx: &Context,
        paths: Vec<PathBuf>,
        event: impl FnOnce(Vec<ReadFile>) -> FileEvent + Send + 'static,
    ) {
        self.start(ctx, move |stage| {
            stage.is_reading.store(true, Ordering::Relaxed);
            event(paths.iter().map(|path| read_file(path)).collect())
        });
    }

    pub fn open(&mut self, ctx: &Context, frame: &Frame, side: Side) {
        let title = format!("Open the {} document", side.name());
        let picked = json_dialog(frame, &title).pick_file();
        let repaint = ctx.clone();
        self.start(ctx, move |stage| match pollster::block_on(picked) {
            Some(file) => {
                stage.is_reading.store(true, Ordering::Relaxed);
                repaint.request_repaint();
                FileEvent::Opened(side, read_file(file.path()))
            }
            None => FileEvent::Cancelled,
        });
    }

    pub fn open_targets(&mut self, ctx: &Context, frame: &Frame) {
        let picked = json_dialog(frame, "Add files to compare").pick_files();
        self.start(ctx, move |_| {
            let files = pollster::block_on(picked).unwrap_or_default();
            FileEvent::Targets(files.iter().map(|file| read_file(file.path())).collect())
        });
    }

    pub fn pick_large(&mut self, ctx: &Context, frame: &Frame, side: Side) {
        let title = format!("Choose the {} file", side.name());
        let picked = json_dialog(frame, &title).pick_file();
        self.start(ctx, move |_| match pollster::block_on(picked) {
            Some(file) => FileEvent::LargePicked(side, file.path().to_path_buf()),
            None => FileEvent::Cancelled,
        });
    }

    /// Ask where to save, then let `write` make the file.
    pub fn save(
        &mut self,
        ctx: &Context,
        frame: &Frame,
        name: &str,
        saved: Saved,
        write: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
    ) {
        let picked = dialog(frame, "Save as").set_file_name(name).save_file();
        self.start(ctx, move |stage| {
            let Some(file) = pollster::block_on(picked) else {
                return FileEvent::SaveCancelled;
            };
            stage.is_writing.store(true, Ordering::Relaxed);
            match write(file.path()) {
                Ok(()) => FileEvent::Saved(saved, file.path().to_path_buf()),
                Err(error) => FileEvent::Failed(format!("Couldn't save the file: {error}")),
            }
        });
    }
}

pub fn write_text(path: &Path, text: &str) -> Result<(), String> {
    write_bytes(path, text.as_bytes())
}

pub fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    replace_file(path, |file| file.write_all(bytes))
}

fn dialog(frame: &Frame, title: &str) -> AsyncFileDialog {
    AsyncFileDialog::new().set_title(title).set_parent(frame)
}

fn json_dialog(frame: &Frame, title: &str) -> AsyncFileDialog {
    let json = [
        "json", "jsonc", "json5", "ndjson", "jsonl", "geojson", "txt",
    ];
    dialog(frame, title)
        .add_filter("JSON", &json)
        .add_filter("All files", &["*"])
}

fn read_file(path: &Path) -> ReadFile {
    let size = fs::metadata(path).map_or(0, |meta| meta.len());
    if size > MOST_LOADED {
        return Ok(Loaded::TooLarge(path.to_path_buf()));
    }
    let source = Source::file(path);
    let bytes = fs::read(path).map_err(|error| error.to_string());
    let decoded = bytes.and_then(decode_text);
    let (text, encoding) =
        decoded.map_err(|error| format!("Couldn't open {}: {error}", source.name))?;
    Ok(Loaded::Text(Content {
        text,
        source: Some(source),
        encoding,
    }))
}
