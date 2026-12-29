//! File dialogs, reading and writing, all away from the interface.

use std::fs;
use std::path::{Path, PathBuf};

use diffract_core::{decode_text, Side};
use eframe::egui::Context;
use eframe::Frame;
use rfd::AsyncFileDialog;

use crate::model::{Content, Source};
use crate::task::{Poll, Task};

/// Larger files are not loaded: together with their comparison they would
/// take more than 30 times their size in memory.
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
    /// Holds the message to show.
    Saved(String),
    Failed(String),
    Cancelled,
}

#[derive(Default)]
pub struct FileTasks(Vec<Task<FileEvent>>);

impl FileTasks {
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.0.is_empty()
    }

    pub fn poll(&mut self) -> Vec<FileEvent> {
        let mut events = Vec::new();
        self.0.retain(|task| match task.poll() {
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

    pub fn read(
        &mut self,
        ctx: &Context,
        paths: Vec<PathBuf>,
        event: impl FnOnce(Vec<ReadFile>) -> FileEvent + Send + 'static,
    ) {
        self.0.push(Task::spawn(ctx, move || {
            event(paths.iter().map(|path| read_file(path)).collect())
        }));
    }

    pub fn open(&mut self, ctx: &Context, frame: &Frame, side: Side) {
        let title = format!("Open the {} document", side.name());
        let picked = json_dialog(frame, &title).pick_file();
        self.0
            .push(Task::spawn(ctx, move || match pollster::block_on(picked) {
                Some(file) => FileEvent::Opened(side, read_file(file.path())),
                None => FileEvent::Cancelled,
            }));
    }

    pub fn open_targets(&mut self, ctx: &Context, frame: &Frame) {
        let picked = json_dialog(frame, "Add files to compare").pick_files();
        self.0.push(Task::spawn(ctx, move || {
            let files = pollster::block_on(picked).unwrap_or_default();
            FileEvent::Targets(files.iter().map(|file| read_file(file.path())).collect())
        }));
    }

    pub fn pick_large(&mut self, ctx: &Context, frame: &Frame, side: Side) {
        let title = format!("Choose the {} file", side.name());
        let picked = json_dialog(frame, &title).pick_file();
        self.0
            .push(Task::spawn(ctx, move || match pollster::block_on(picked) {
                Some(file) => FileEvent::LargePicked(side, file.path().to_path_buf()),
                None => FileEvent::Cancelled,
            }));
    }

    /// Ask where to save, then let `write` make the file.
    pub fn save(
        &mut self,
        ctx: &Context,
        frame: &Frame,
        name: &str,
        message: String,
        write: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
    ) {
        let picked = dialog(frame, "Save as").set_file_name(name).save_file();
        self.0.push(Task::spawn(ctx, move || {
            let Some(file) = pollster::block_on(picked) else {
                return FileEvent::Cancelled;
            };
            match write(file.path()) {
                Ok(()) => FileEvent::Saved(message),
                Err(error) => FileEvent::Failed(format!("Couldn't save the file: {error}")),
            }
        }));
    }
}

pub fn write_text(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|error| error.to_string())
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
    let name = path.file_name().unwrap_or(path.as_os_str());
    let name = name.to_string_lossy().into_owned();
    let bytes = fs::read(path).map_err(|error| error.to_string());
    let text = bytes.and_then(decode_text);
    let text = text.map_err(|error| format!("Couldn't open {name}: {error}"))?;
    Ok(Loaded::Text(Content {
        text,
        source: Some(Source {
            name,
            path: Some(path.to_path_buf()),
        }),
    }))
}
