//! Copying and saving results.

use std::collections::HashSet;
use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::Arc;

use diffract_core::huge::Outcome;
use diffract_core::{with_big_stack, Session, Side};
use eframe::egui::Context;
use eframe::Frame;

use super::files::{write_text, Saved};
use super::{App, Export};
use crate::format::counted;
use crate::model::labels::path_label;
use crate::model::Comparison;
use crate::replace::replace_file;
use crate::report;

impl App {
    /// Export the latest comparison, or the one that is on its way.
    pub(super) fn export(&mut self, ctx: &Context, frame: &Frame, what: Export) {
        if !self.comparer.is_idle() {
            self.waiting_export = Some(what);
            return;
        }
        let Some(comparison) = self.model.comparison.clone() else {
            return;
        };
        let Some(session) = comparison.session() else {
            let message = "Both documents need to be valid JSON first";
            self.toasts.show(message);
            return;
        };
        match what {
            Export::CopyPatch => {
                self.copy_made(ctx, "JSON Patch copied", || session.patch());
            }
            Export::SavePatch => {
                let name = "changes.patch.json";
                self.save_made(ctx, frame, name, "JSON Patch saved", &comparison, |s| {
                    s.patch()
                });
            }
            Export::SaveDiff => {
                self.save_made(ctx, frame, "diff.txt", "Diff saved", &comparison, |s| {
                    s.inline_text()
                });
            }
            Export::SaveReport => {
                let text = report::build(&self.model, session);
                let write = move |path: &Path| write_text(path, &text);
                let saved = Saved::export("Report saved");
                self.files.save(ctx, frame, "diff-report.md", saved, write);
            }
            Export::CopyPaths => self.copy_paths(ctx, session),
            Export::CopyShown(side) => {
                let message = format!("{} copied as shown", side.name());
                self.copy_made(ctx, &message, || session.shown_text(side));
            }
            Export::SaveShown(side) => {
                let name = self.shown_name(side);
                let message = format!("{} saved", side.name());
                self.save_made(ctx, frame, &name, &message, &comparison, move |s| {
                    s.shown_text(side)
                });
            }
        }
    }

    fn copy_made(&mut self, ctx: &Context, message: &str, make: impl FnOnce() -> String + Send) {
        match with_big_stack(make) {
            Ok(text) if text.is_empty() => self.toasts.show("There is nothing to copy"),
            Ok(text) => {
                ctx.copy_text(text);
                self.toasts.show(message);
            }
            Err(error) => self.toasts.show(format!("Export failed: {error}")),
        }
    }

    fn save_made(
        &mut self,
        ctx: &Context,
        frame: &Frame,
        name: &str,
        message: &str,
        comparison: &Arc<Comparison>,
        make: impl FnOnce(&Session) -> String + Send + 'static,
    ) {
        let comparison = comparison.clone();
        let write = move |path: &Path| {
            let make = || comparison.session().map(make).unwrap_or_default();
            write_text(path, &with_big_stack(make)?)
        };
        self.files
            .save(ctx, frame, name, Saved::export(message), write);
    }

    fn copy_paths(&mut self, ctx: &Context, session: &Session) {
        let mut seen = HashSet::new();
        let changes = session.cmp.changes.iter().zip(&session.cmp.hidden);
        let paths = changes
            .filter(|(_, hidden)| !**hidden)
            .map(|(change, _)| path_label(change.path()));
        let paths: Vec<&str> = paths.filter(|path| seen.insert(*path)).collect();
        ctx.copy_text(paths.join("\n"));
        let copied = counted(paths.len(), "path", "paths");
        self.toasts.show(format!("{copied} copied"));
    }

    fn shown_name(&self, side: Side) -> String {
        let name = self.model.documents[side].file_name();
        let base = match name {
            Some(name) => name.rsplit_once('.').map_or(name, |(base, _)| base),
            None if side == Side::Left => "original",
            None => "modified",
        };
        let kind = if self.model.filter_query.trim().is_empty() {
            "formatted"
        } else {
            "filtered"
        };
        format!("{base}-{kind}.json")
    }

    pub(super) fn save_large_report(
        &mut self,
        ctx: &Context,
        frame: &Frame,
        outcome: Arc<Outcome>,
    ) {
        let write = move |path: &Path| {
            replace_file(path, |file| {
                let mut report = File::open(outcome.report())?;
                io::copy(&mut report, file).map(|_| ())
            })
        };
        let saved = Saved::export("Report saved");
        self.files
            .save(ctx, frame, "differences.ndjson", saved, write);
    }
}
