//! Opening, changing and saving the two documents.

use std::path::Path;
use std::sync::Arc;

use diffract_core::huge::Outcome;
use diffract_core::{with_big_stack, Side, Sides, Transform};
use eframe::egui::Context;
use eframe::Frame;

use super::comparing::Pause;
use super::files::{write_bytes, FileEvent, Loaded, ReadFile, Saved};
use super::replacing::UndoView;
use super::{App, DocumentAction};
use crate::model::{Content, Source, View, PASTED};

impl App {
    pub(super) fn document_action(
        &mut self,
        ctx: &Context,
        frame: &Frame,
        side: Side,
        action: DocumentAction,
    ) {
        let name = side.name();
        match action {
            DocumentAction::Edited => {
                self.check_undo_offer();
                self.stop_closing();
                self.compare(ctx, Pause::Editing);
            }
            DocumentAction::Open => self.files.open(ctx, frame, side),
            DocumentAction::Paste => self.paste(ctx, side),
            DocumentAction::Copy => {
                ctx.copy_text(self.model.documents[side].output());
                self.toasts.show(format!("Copied {name}"));
            }
            DocumentAction::Save => self.save_document(ctx, frame, side),
            DocumentAction::Format => self.rewrite(ctx, side, Transform::Format),
            DocumentAction::Minify => self.rewrite(ctx, side, Transform::Minify),
            DocumentAction::Sort => {
                if self
                    .model
                    .settings
                    .options
                    .active_sort_rules()
                    .next()
                    .is_none()
                {
                    self.are_options_open = true;
                    let message = "Set up a sort rule first, then press Sort again";
                    self.toasts.show(message);
                    return;
                }
                self.rewrite(ctx, side, Transform::Sort);
            }
            DocumentAction::Clear => {
                let message = format!("{name} cleared");
                let nothing = [(side, Content::default())];
                self.replace_documents(ctx, message, UndoView::Keep, nothing);
            }
        }
    }

    fn paste(&mut self, ctx: &Context, side: Side) {
        let text = arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text());
        let text = match text {
            Ok(text) if !text.trim().is_empty() => text,
            Ok(_) | Err(arboard::Error::ContentNotAvailable) => {
                self.toasts.show("There is no text in the clipboard");
                return;
            }
            Err(error) => {
                self.toasts
                    .show(format!("Couldn't read the clipboard: {error}"));
                return;
            }
        };
        let message = format!("Pasted into {}", side.name());
        let content = Content {
            text,
            source: Some(Source::named(PASTED)),
            ..Content::default()
        };
        self.replace_documents(ctx, message, UndoView::Keep, [(side, content)]);
    }

    pub(super) fn save_document(&mut self, ctx: &Context, frame: &Frame, side: Side) {
        let document = &mut self.model.documents[side];
        if document.text().is_empty() {
            self.toasts.show(format!("{} is empty", side.name()));
            return;
        }
        let state = document.editor.keep_state();
        let name = document.file_name().unwrap_or(match side {
            Side::Left => "original.json",
            Side::Right => "modified.json",
        });
        let bytes = document.to_bytes();
        let saved = Saved {
            message: format!("{} saved", side.name()),
            state: Some(state),
        };
        let write = move |path: &Path| write_bytes(path, &bytes);
        self.files.save(ctx, frame, name, saved, write);
    }

    pub(super) fn swap(&mut self, ctx: &Context) {
        let documents = &mut self.model.documents;
        std::mem::swap(&mut documents.left, &mut documents.right);
        self.replacements.swap_sides();
        self.compare(ctx, Pause::None);
    }

    pub(super) fn clear_both(&mut self, ctx: &Context) {
        let nothing = Side::BOTH.map(|side| (side, Content::default()));
        self.replace_documents(ctx, "Both documents cleared", UndoView::Keep, nothing);
    }

    pub(super) fn load_sample(&mut self, ctx: &Context) {
        let sample = |name: &str, text: &str| Content {
            text: text.trim_end().to_string(),
            source: Some(Source::named(name)),
            ..Content::default()
        };
        let left = include_str!("../../assets/order-v1.json");
        let right = include_str!("../../assets/order-v2.json");
        let documents = [
            (Side::Left, sample("order-v1.json", left)),
            (Side::Right, sample("order-v2.json", right)),
        ];
        self.replace_documents(ctx, "Sample loaded", UndoView::Restore, documents);
        if self.model.settings.view == View::Edit {
            self.set_view(View::Split);
        }
    }

    pub(super) fn handle_file_event(&mut self, ctx: &Context, frame: &Frame, event: FileEvent) {
        match event {
            FileEvent::Cancelled => {}
            FileEvent::Saved(saved, path) => {
                self.toasts.show(saved.message);
                if let Some(state) = saved.state {
                    let Sides { left, right } = &mut self.model.documents;
                    let replaced = self.replacements.documents_mut();
                    for document in [left, right].into_iter().chain(replaced) {
                        document.mark_saved(state, &path);
                    }
                    self.save_next(ctx, frame);
                }
            }
            FileEvent::Failed(message) => {
                self.toasts.show(message);
                self.stop_closing();
            }
            FileEvent::FoundLost(lost) => self.restore_lost(ctx, *lost),
            FileEvent::SaveCancelled => self.stop_closing(),
            FileEvent::LargePicked(side, path) => self.large.set_file(side, &path),
            FileEvent::Opened(side, file) => self.open_all(ctx, side, vec![file]),
            FileEvent::Dropped(side, files) => self.open_all(ctx, side, files),
            FileEvent::Started(files) => {
                let is_pair = files.iter().filter(|file| file.is_ok()).count() == 2;
                self.set_view(if is_pair { View::Split } else { View::Edit });
                self.open_all(ctx, Side::Left, files);
            }
            FileEvent::Targets(files) => self.add_targets(files),
        }
    }

    /// Add files to the many view.
    fn add_targets(&mut self, files: Vec<ReadFile>) {
        let mut problems = Vec::new();
        for file in files {
            match file {
                Ok(Loaded::Text(content)) => {
                    let name = content.source.map_or(String::new(), |s| s.name);
                    self.many.add(&name, content.text);
                }
                Ok(Loaded::TooLarge(path)) => {
                    let name = Source::file(&path).name;
                    problems.push(format!("{name} is too large to compare with several files"));
                }
                Err(problem) => problems.push(problem),
            }
        }
        if !problems.is_empty() {
            self.toasts.show(problems.join("\n"));
        }
    }

    /// Open a file into one side, or two files into both.
    fn open_all(&mut self, ctx: &Context, side: Side, files: Vec<ReadFile>) {
        // A file that cannot be read keeps its side, so the other one does too.
        let first = if files.len() >= 2 { Side::Left } else { side };
        let mut problems = Vec::new();
        let mut loaded = Vec::new();
        for (side, file) in [first, first.other()].into_iter().zip(files) {
            match file {
                Ok(file) => loaded.push((side, file)),
                Err(problem) => problems.push(problem),
            }
        }
        let is_too_large = |(_, file): &(Side, Loaded)| matches!(file, Loaded::TooLarge(_));
        if loaded.iter().any(is_too_large) {
            self.open_large(ctx, loaded, problems);
            return;
        }
        let mut names = Vec::new();
        let mut contents = Vec::new();
        for (side, file) in loaded {
            if let Loaded::Text(content) = file {
                names.extend(content.source.as_ref().map(|source| source.name.clone()));
                contents.push((side, content));
            }
        }
        if contents.is_empty() {
            self.toasts.show(problems.join("\n"));
            return;
        }
        let has_problem = !problems.is_empty();
        problems.push(format!("Opened {}", names.join(" and ")));
        let message = problems.join("\n");
        let is_shown = self.replace_documents(ctx, message.as_str(), UndoView::Keep, contents);
        if has_problem && !is_shown {
            self.toasts.show(message);
        }
    }

    /// Show files that are too large to load, and what was opened with them.
    fn open_large(&mut self, ctx: &Context, files: Vec<(Side, Loaded)>, mut problems: Vec<String>) {
        let first = files.first().map_or(Side::Left, |(side, _)| *side);
        for (side, file) in files {
            let path = match file {
                Loaded::TooLarge(path) => Some(path),
                Loaded::Text(content) => content.source.and_then(|source| source.path),
            };
            if let Some(path) = path {
                self.large.set_file(side, &path);
            }
        }
        self.set_view(View::Large);
        problems.push(match self.large.view_files(ctx, first) {
            Ok(()) => "Large files open here, for reading and searching only".into(),
            Err(problem) => problem,
        });
        self.toasts.show(problems.join("\n"));
    }

    /// Open a target of the many view as the Modified document.
    pub(super) fn open_pair(&mut self, ctx: &Context, target: usize, path: String) {
        let Some(target) = self.many.target(target) else {
            return;
        };
        let content = Content {
            text: target.text.clone(),
            source: Some(Source::named(&target.name)),
            ..Content::default()
        };
        let message = format!("Opened {} as Modified", target.name);
        self.replace_documents(ctx, message, UndoView::Restore, [(Side::Right, content)]);
        self.select_after_comparing = Some(path);
        self.compare(ctx, Pause::None);
        self.set_view(View::Split);
    }

    /// Open a record that differs in two large files.
    pub(super) fn open_sample(&mut self, ctx: &Context, outcome: &Arc<Outcome>, index: usize) {
        let Some(sample) = outcome.samples.get(index) else {
            return;
        };
        let indent = self.model.settings.options.indent.width();
        let records = with_big_stack(|| outcome.records(sample, indent));
        let records = match records.and_then(|records| records) {
            Ok(records) => records,
            Err(error) => {
                self.toasts.show(error);
                return;
            }
        };
        let is_pair = records.left.is_some() && records.right.is_some();
        let content = |side: Side, text: Option<String>| {
            let (Some(text), Some(at)) = (text, sample.records[side]) else {
                return Content::default();
            };
            let path = &outcome.files[side].path;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            Content {
                text,
                source: Some(Source {
                    name: format!("{name} #{}", at.ordinal),
                    path: Some(path.clone()),
                }),
                ..Content::default()
            }
        };
        let message = format!("Opened {}", sample.key);
        let documents = [
            (Side::Left, content(Side::Left, records.left)),
            (Side::Right, content(Side::Right, records.right)),
        ];
        self.replace_documents(ctx, message, UndoView::Restore, documents);
        self.set_view(if is_pair { View::Split } else { View::Edit });
    }
}
