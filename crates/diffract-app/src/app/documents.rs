//! Opening, changing and saving the two documents.

use std::sync::Arc;

use diffract_core::huge::Outcome;
use diffract_core::{transform, with_big_stack, Side, Sides, Transform};
use eframe::egui::Context;
use eframe::Frame;

use super::comparing::Pause;
use super::files::{write_text, FileEvent, Loaded, ReadFile};
use super::{App, DocumentAction};
use crate::model::{Content, Source, View, PASTED};

/// How things were before a whole document was replaced.
pub(super) struct Before {
    /// Only what was replaced: the other document may be edited since.
    contents: Sides<Option<Content>>,
    /// Set when the view should go back as well.
    view: Option<View>,
}

/// Whether Undo also returns to the view before.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum UndoView {
    Keep,
    Restore,
}

impl App {
    pub(super) fn set_document(&mut self, ctx: &Context, side: Side, content: Content) {
        self.model.documents[side].set(content);
        self.compare(ctx, Pause::None);
    }

    /// Replacing whole documents is outside the editors' own undo, so the
    /// message about it offers a way back.
    pub(super) fn undoable(
        &mut self,
        message: impl Into<String>,
        view: UndoView,
        change: impl FnOnce(&mut App),
    ) {
        let documents = &self.model.documents;
        let had_text = Side::BOTH.iter().any(|side| !documents[*side].is_blank());
        let mut contents = Sides::from_fn(|side| Some(documents[side].content()));
        let view = (view == UndoView::Restore).then_some(self.model.settings.view);
        change(self);
        if had_text {
            for side in Side::BOTH {
                let now = Some(self.model.documents[side].content());
                if contents[side] == now {
                    contents[side] = None;
                }
            }
            self.before = Some(Before { contents, view });
            self.toasts.show_undoable(message);
        } else {
            self.before = None;
            self.toasts.hide_undoable();
        }
    }

    /// Undo must not throw away what was typed after a replacement.
    fn forget_before(&mut self, side: Side) {
        let Some(before) = &mut self.before else {
            return;
        };
        before.contents[side] = None;
        if before.contents[side.other()].is_none() {
            self.before = None;
            self.toasts.hide_undoable();
        }
    }

    pub(super) fn undo(&mut self, ctx: &Context) {
        self.toasts.hide();
        let Some(before) = self.before.take() else {
            return;
        };
        let Sides { left, right } = before.contents;
        for (side, content) in [(Side::Left, left), (Side::Right, right)] {
            if let Some(content) = content {
                self.set_document(ctx, side, content);
            }
        }
        if let Some(view) = before.view {
            self.set_view(view);
        }
    }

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
                self.forget_before(side);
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
                self.undoable(message, UndoView::Keep, |app| {
                    app.set_document(ctx, side, Content::default());
                });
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
        let source = Some(Source::named(PASTED));
        self.undoable(message, UndoView::Keep, |app| {
            app.set_document(ctx, side, Content { text, source });
        });
    }

    fn save_document(&mut self, ctx: &Context, frame: &Frame, side: Side) {
        let document = &self.model.documents[side];
        if document.text().is_empty() {
            self.toasts.show(format!("{} is empty", side.name()));
            return;
        }
        let name = document.file_name().unwrap_or(match side {
            Side::Left => "original.json",
            Side::Right => "modified.json",
        });
        let text = document.output();
        let message = format!("{} saved", side.name());
        let write = move |path: &std::path::Path| write_text(path, &text);
        self.files.save(ctx, frame, name, message, write);
    }

    fn rewrite(&mut self, ctx: &Context, side: Side, how: Transform) {
        let document = &mut self.model.documents[side];
        if document.is_blank() {
            return;
        }
        let options = self.model.settings.options.to_core(&Default::default());
        let changed = with_big_stack(|| transform(document.text(), how, &options));
        let text = match changed {
            Ok(Ok(text)) => text,
            Ok(Err(error)) => {
                let message = format!("{} isn't valid JSON: {}", side.name(), error.message);
                self.toasts.show(message);
                return;
            }
            Err(error) => {
                self.toasts.show(error);
                return;
            }
        };
        if text != document.text() {
            // One step of the editor's own undo.
            document.editor.rewrite(&text);
            self.forget_before(side);
            self.compare(ctx, Pause::None);
        }
        if how == Transform::Sort {
            self.toasts.show(format!("{} sorted", side.name()));
        }
    }

    pub(super) fn swap(&mut self, ctx: &Context) {
        let documents = &mut self.model.documents;
        std::mem::swap(&mut documents.left, &mut documents.right);
        if let Some(Before { contents, .. }) = &mut self.before {
            std::mem::swap(&mut contents.left, &mut contents.right);
        }
        self.compare(ctx, Pause::None);
    }

    pub(super) fn clear_both(&mut self, ctx: &Context) {
        self.undoable("Both documents cleared", UndoView::Keep, |app| {
            for side in Side::BOTH {
                app.set_document(ctx, side, Content::default());
            }
        });
    }

    pub(super) fn load_sample(&mut self, ctx: &Context) {
        let sample = |name: &str, text: &str| Content {
            text: text.trim_end().to_string(),
            source: Some(Source::named(name)),
        };
        self.undoable("Sample loaded", UndoView::Restore, |app| {
            let left = include_str!("../../assets/order-v1.json");
            let right = include_str!("../../assets/order-v2.json");
            app.set_document(ctx, Side::Left, sample("order-v1.json", left));
            app.set_document(ctx, Side::Right, sample("order-v2.json", right));
            if app.model.settings.view == View::Edit {
                app.set_view(View::Split);
            }
        });
    }

    pub(super) fn handle_file_event(&mut self, ctx: &Context, event: FileEvent) {
        match event {
            FileEvent::Cancelled => {}
            FileEvent::Saved(message) | FileEvent::Failed(message) => self.toasts.show(message),
            FileEvent::LargePicked(side, path) => self.large.set_file(side, &path),
            FileEvent::Opened(side, file) => self.open_all(ctx, side, vec![file]),
            FileEvent::Dropped(side, files) => self.open_all(ctx, side, files),
            FileEvent::Started(files) => {
                let is_pair = files.iter().filter(|file| file.is_ok()).count() == 2;
                self.set_view(if is_pair { View::Split } else { View::Edit });
                self.open_all(ctx, Side::Left, files);
            }
            FileEvent::Targets(files) => {
                for file in self.readable(files) {
                    match file {
                        Loaded::Text(content) => {
                            let name = content.source.map_or(String::new(), |s| s.name);
                            self.many.add(&name, content.text);
                        }
                        Loaded::TooLarge(path) => {
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            let message =
                                format!("{name} is too large to compare with several files");
                            self.toasts.show(message);
                        }
                    }
                }
            }
        }
    }

    /// Open a file into one side, or two files into both.
    fn open_all(&mut self, ctx: &Context, side: Side, files: Vec<ReadFile>) {
        // A file that cannot be read keeps its side, so the other one does too.
        let first = if files.len() >= 2 { Side::Left } else { side };
        let sides = [first, first.other()];
        let files: Vec<(Side, Loaded)> = sides
            .into_iter()
            .zip(files)
            .flat_map(|(side, file)| {
                let file = self.readable(vec![file]).pop();
                file.map(|file| (side, file))
            })
            .collect();
        let is_too_large = |(_, file): &(Side, Loaded)| matches!(file, Loaded::TooLarge(_));
        if files.iter().any(is_too_large) {
            self.open_large(ctx, files);
            return;
        }
        let files: Vec<(Side, Content)> = files
            .into_iter()
            .filter_map(|(side, file)| match file {
                Loaded::Text(content) => Some((side, content)),
                Loaded::TooLarge(_) => None,
            })
            .collect();
        let names: Vec<&str> = files
            .iter()
            .filter_map(|(_, file)| Some(file.source.as_ref()?.name.as_str()))
            .collect();
        if names.is_empty() {
            return;
        }
        let message = format!("Opened {}", names.join(" and "));
        self.undoable(message, UndoView::Keep, |app| {
            for (side, file) in files {
                app.set_document(ctx, side, file);
            }
        });
    }

    /// Show files that are too large to load, and what was opened with them.
    fn open_large(&mut self, ctx: &Context, files: Vec<(Side, Loaded)>) {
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
        let message = match self.large.view_files(ctx, first) {
            Ok(()) => "Large files open here, for reading and searching only".into(),
            Err(problem) => problem,
        };
        self.toasts.show(message);
    }

    /// The files that could be read. The others are reported.
    fn readable(&mut self, files: Vec<ReadFile>) -> Vec<Loaded> {
        let mut contents = Vec::new();
        let mut errors = Vec::new();
        for file in files {
            match file {
                Ok(content) => contents.push(content),
                Err(error) => errors.push(error),
            }
        }
        if !errors.is_empty() {
            self.toasts.show(errors.join("\n"));
        }
        contents
    }

    /// Open a target of the many view as the Modified document.
    pub(super) fn open_pair(&mut self, ctx: &Context, target: usize, path: String) {
        let Some(target) = self.many.target(target) else {
            return;
        };
        let content = Content {
            text: target.text.clone(),
            source: Some(Source::named(&target.name)),
        };
        let message = format!("Opened {} as Modified", target.name);
        self.undoable(message, UndoView::Restore, |app| {
            app.select_after_comparing = Some(path);
            app.set_document(ctx, Side::Right, content);
            app.set_view(View::Split);
        });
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
            }
        };
        let message = format!("Opened {}", sample.key);
        self.undoable(message, UndoView::Restore, |app| {
            app.set_document(ctx, Side::Left, content(Side::Left, records.left));
            app.set_document(ctx, Side::Right, content(Side::Right, records.right));
            app.set_view(if is_pair { View::Split } else { View::Edit });
        });
    }
}
