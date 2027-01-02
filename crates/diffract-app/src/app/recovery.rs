//! Copies of documents that no file has yet, for when the app or the computer
//! stops. They are removed when the app is closed.

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use diffract_core::{decode_text, Side, Sides};
use eframe::egui::Context;
use serde::{Deserialize, Serialize};

use super::files::FileEvent;
use super::replacing::UndoView;
use super::App;
use crate::editor::TextState;
use crate::model::{Content, Document, Source, View};
use crate::task::{Poll, Task};

/// How long a change may be without a copy.
const WAIT: f64 = 5.0;

/// Says what the copies are. Written last, so copies without it are
/// incomplete.
const CONTENTS: &str = "contents.json";

/// Locked as long as the app that writes the copies runs.
const LOCK: &str = "lock";

pub struct Recovery {
    /// Holds a folder for each running app, and for those that crashed.
    root: PathBuf,
    /// Made when there is something to write.
    own: Option<Folder>,
    /// The texts that `own` holds.
    copied: Sides<Option<TextState>>,
    /// When to write the next copies.
    due: Option<f64>,
    task: Option<Task<io::Result<()>>>,
    /// What was restored, until `own` holds it too.
    restored: Option<Folder>,
    has_failed: bool,
}

struct Folder {
    path: PathBuf,
    _lock: File,
}

/// Documents of an app that did not end as it should.
pub struct Lost {
    folder: Folder,
    documents: Vec<(Side, Content)>,
}

#[derive(Default, Serialize, Deserialize)]
struct Contents {
    original: Option<Origin>,
    modified: Option<Origin>,
}

/// Where a copied document came from.
#[derive(Serialize, Deserialize)]
struct Origin {
    name: Option<String>,
    path: Option<PathBuf>,
}

struct Copied {
    side: Side,
    bytes: Vec<u8>,
    origin: Origin,
}

impl Recovery {
    pub fn new(root: PathBuf) -> Recovery {
        Recovery {
            root,
            own: None,
            copied: Sides::new(None, None),
            due: None,
            task: None,
            restored: None,
            has_failed: false,
        }
    }

    /// Write copies some time after a document changed. Returns a problem
    /// once.
    fn update(&mut self, ctx: &Context, documents: &Sides<Document>) -> Option<String> {
        match self.task.as_ref().map(Task::poll) {
            None => {}
            Some(Poll::Running) => return None,
            Some(Poll::Done(Ok(()))) => {
                self.task = None;
                remove(self.restored.take());
            }
            Some(Poll::Done(Err(error))) => return self.fail(&error.to_string()),
            Some(Poll::Failed) => return self.fail("it stopped unexpectedly"),
        }
        let wanted = Sides::from_fn(|side| {
            let document = &documents[side];
            document.is_unsaved().then(|| document.editor.state())
        });
        if self.has_failed || wanted == self.copied {
            self.due = None;
            return None;
        }
        let now = ctx.input(|i| i.time);
        let due = *self.due.get_or_insert(now + WAIT);
        if now < due {
            ctx.request_repaint_after_secs((due - now) as f32);
            return None;
        }
        self.due = None;
        let folder = match &self.own {
            Some(own) => own.path.clone(),
            None => match Folder::create(&self.root) {
                Ok(own) => self.own.insert(own).path.clone(),
                Err(error) => return self.fail(&error.to_string()),
            },
        };
        let unsaved = Side::BOTH
            .into_iter()
            .filter(|side| wanted[*side].is_some());
        let copies: Vec<Copied> = unsaved.map(|side| copy(side, &documents[side])).collect();
        self.copied = wanted;
        self.task = Some(Task::spawn(ctx, move || write(&folder, &copies)));
        None
    }

    fn fail(&mut self, error: &str) -> Option<String> {
        self.task = None;
        self.has_failed = true;
        let message = "Changes that are not saved yet cannot be kept for after a crash";
        Some(format!("{message}: {error}"))
    }

    /// The app ends as it should.
    pub fn end(&mut self) {
        if let Some(task) = self.task.take() {
            task.wait();
        }
        remove(self.own.take());
        remove(self.restored.take());
    }

    /// Look for documents that a crash left behind, latest first.
    pub fn find_lost(root: &Path) -> Option<Lost> {
        let folders = fs::read_dir(root).ok()?.flatten();
        let mut folders: Vec<_> = folders
            .filter_map(|folder| {
                let contents = fs::metadata(folder.path().join(CONTENTS)).ok()?;
                Some((contents.modified().ok()?, folder.path()))
            })
            .collect();
        folders.sort();
        folders.into_iter().rev().find_map(|(_, path)| {
            let folder = Folder::take_over(path)?;
            let documents = read(&folder.path);
            if documents.is_empty() && folder.is_finished() {
                remove(Some(folder));
                return None;
            }
            let is_tried = !documents.is_empty() && folder.may_be_tried();
            is_tried.then_some(Lost { folder, documents })
        })
    }
}

impl Folder {
    fn create(root: &Path) -> io::Result<Folder> {
        fs::create_dir_all(root)?;
        let path = tempfile::Builder::new()
            .prefix("documents-")
            .tempdir_in(root)?
            .keep();
        let lock = File::create(path.join(LOCK))?;
        lock.lock()?;
        Ok(Folder { path, _lock: lock })
    }

    /// `None` while the app it belongs to runs.
    fn take_over(path: PathBuf) -> Option<Folder> {
        let lock = File::options().write(true).open(path.join(LOCK)).ok()?;
        lock.try_lock().ok()?;
        Some(Folder { path, _lock: lock })
    }
}

impl Folder {
    /// Everything in it was saved before the app stopped.
    fn is_finished(&self) -> bool {
        let contents = fs::read(self.path.join(CONTENTS)).ok();
        let contents = contents.and_then(|c| serde_json::from_slice::<Contents>(&c).ok());
        contents.is_some_and(|c| c.original.is_none() && c.modified.is_none())
    }

    /// Counts how often its documents were opened. They may be what the app
    /// stops at, and it has to start again some time. Then they stay here.
    fn may_be_tried(&self) -> bool {
        const MOST: usize = 2;
        let file = self.path.join("tries");
        let tries = fs::read(&file).map_or(0, |tries| tries.len());
        tries < MOST && fs::write(file, "x".repeat(tries + 1)).is_ok()
    }
}

fn remove(folder: Option<Folder>) {
    let Some(Folder { path, _lock }) = folder else {
        return;
    };
    // Windows does not remove open files.
    drop(_lock);
    if let Err(error) = fs::remove_dir_all(&path) {
        log::warn!("could not remove {}: {error}", path.display());
    }
}

fn copy(side: Side, document: &Document) -> Copied {
    let source = document.source.as_ref();
    Copied {
        side,
        bytes: document.to_bytes(),
        origin: Origin {
            name: source.map(|source| source.name.clone()),
            path: source.and_then(|source| source.path.clone()),
        },
    }
}

fn file_name(side: Side) -> &'static str {
    match side {
        Side::Left => "original.json",
        Side::Right => "modified.json",
    }
}

fn write(folder: &Path, copies: &[Copied]) -> io::Result<()> {
    let mut contents = Contents::default();
    for copied in copies {
        replace(&folder.join(file_name(copied.side)), &copied.bytes)?;
        let origin = Origin {
            name: copied.origin.name.clone(),
            path: copied.origin.path.clone(),
        };
        match copied.side {
            Side::Left => contents.original = Some(origin),
            Side::Right => contents.modified = Some(origin),
        }
    }
    replace(&folder.join(CONTENTS), &serde_json::to_vec(&contents)?)?;
    for side in Side::BOTH {
        if !copies.iter().any(|copied| copied.side == side) {
            match fs::remove_file(folder.join(file_name(side))) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
    }
    Ok(())
}

/// A crash in between leaves the old file.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = path.with_extension("new");
    let mut file = File::create(&new)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(new, path)
}

fn read(folder: &Path) -> Vec<(Side, Content)> {
    let contents = fs::read(folder.join(CONTENTS)).ok();
    let contents = contents.and_then(|bytes| serde_json::from_slice::<Contents>(&bytes).ok());
    let Contents { original, modified } = contents.unwrap_or_default();
    let sides = [(Side::Left, original), (Side::Right, modified)];
    let read = |(side, origin): (Side, Option<Origin>)| {
        let origin = origin?;
        let bytes = fs::read(folder.join(file_name(side))).ok()?;
        let (text, encoding) = decode_text(bytes).ok()?;
        let source = origin.name.map(|name| Source {
            name,
            path: origin.path,
        });
        let content = Content {
            text,
            source,
            encoding,
        };
        Some((side, content))
    };
    sides.into_iter().filter_map(read).collect()
}

impl App {
    pub(super) fn keep_copies(&mut self, ctx: &Context) {
        let Some(recovery) = &mut self.recovery else {
            return;
        };
        if let Some(problem) = recovery.update(ctx, &self.model.documents) {
            self.toasts.show(problem);
        }
    }

    pub(super) fn look_for_lost(&mut self, ctx: &Context) {
        if let Some(recovery) = &self.recovery {
            let root = recovery.root.clone();
            self.files
                .look(ctx, move || match Recovery::find_lost(&root) {
                    Some(lost) => FileEvent::FoundLost(Box::new(lost)),
                    None => FileEvent::Cancelled,
                });
        }
    }

    /// Bring back what was not saved when the app stopped.
    pub(super) fn restore_lost(&mut self, ctx: &Context, lost: Lost) {
        let names: Vec<&str> = lost.documents.iter().map(|(side, _)| side.name()).collect();
        let sides: Vec<Side> = lost.documents.iter().map(|(side, _)| *side).collect();
        let what = names.join(" and ");
        let message = format!("Restored {what}, not saved when Diffract stopped last time");
        if !self.replace_documents(ctx, message.as_str(), UndoView::Keep, lost.documents) {
            self.toasts.show_longer(message);
        }
        self.set_view(View::Edit);
        for side in sides {
            self.model.documents[side].mark_unsaved();
        }
        if let Some(recovery) = &mut self.recovery {
            recovery.restored = Some(lost.folder);
        }
    }
}
