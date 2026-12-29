//! Views, the selected difference, and what happens after a comparison.

use std::sync::Arc;

use diffract_core::{ChangeKind, Side};

use super::App;
use crate::model::{Comparison, View};

impl App {
    pub(super) fn set_view(&mut self, view: View) {
        self.model.settings.view = view;
        if let Some(change) = self.model.changes.selected() {
            self.show_change(change);
        }
        if view == View::Many {
            self.many.refresh();
        }
    }

    /// Select a difference without moving the view.
    pub(super) fn select(&mut self, change: usize) {
        self.model.changes.select(Some(change));
        self.sidebar.reveal(change);
    }

    pub(super) fn select_and_show(&mut self, change: Option<usize>) {
        if let Some(change) = change {
            self.select(change);
            self.show_change(change);
        }
    }

    /// Bring a difference into the current view.
    fn show_change(&mut self, index: usize) {
        match self.model.settings.view {
            View::Edit => self.show_in_editors(index),
            View::Split | View::Inline => self.diff.reveal(index),
            View::Table => self.table.reveal(index, &self.model),
            View::Many | View::Large => {}
        }
    }

    fn show_in_editors(&mut self, index: usize) {
        let Some(comparison) = self.model.comparison.clone() else {
            return;
        };
        let change = comparison.session().and_then(|s| s.cmp.changes.get(index));
        let Some(change) = change else {
            return;
        };
        for side in Side::BOTH {
            let editor = &mut self.model.documents[side].editor;
            match change.span_in(side) {
                Some(span) => {
                    let range = span.start as usize..span.end as usize;
                    editor.show_range(range, Some(change.kind));
                }
                None => editor.clear_band(),
            }
        }
    }

    pub(super) fn go_to_error(&mut self, side: Side) {
        let Some(comparison) = self.model.comparison.clone() else {
            return;
        };
        let Some(error) = comparison.error(side) else {
            return;
        };
        self.model.settings.view = View::Edit;
        let editor = &mut self.model.documents[side].editor;
        let start = error.offset as usize;
        let length = editor.text()[start.min(editor.text().len())..]
            .chars()
            .next()
            .map_or(0, char::len_utf8);
        editor.show_range(start..start + length, None);
        editor.focus();
    }

    /// Take in a new comparison, keeping the selection where possible.
    pub(super) fn show_comparison(&mut self, comparison: Arc<Comparison>) {
        let selected = self.model.selected_change();
        let selected = selected.map(|c| (c.path().to_string(), Some(c.kind)));
        let wanted = self.select_after_comparing.take();
        let was_stepping = self.diff.forget_changes() | self.table.forget_changes();
        self.sidebar.forget_changes();
        if self.model.settings.view != View::Table {
            self.table.unload();
        }
        let must_show = was_stepping || wanted.is_some();
        let wanted = wanted.map(|path| (path, None)).or(selected);

        self.model.comparison = Some(comparison);
        // A kind that is no longer offered must not keep hiding things.
        if let (Some(kind), Some(session)) = (self.model.changes.kind, self.model.session()) {
            if session.counts.get(kind) == 0 {
                self.model.changes.kind = None;
            }
        }
        self.model.changes.select(None);
        self.model.refresh_changes();
        let found = wanted.and_then(|(path, kind)| self.find_change(&path, kind));
        match found {
            Some(change) if must_show => self.select_and_show(Some(change)),
            Some(change) => self.model.changes.select(Some(change)),
            None => {
                for side in Side::BOTH {
                    self.model.documents[side].editor.clear_band();
                }
            }
        }
        self.many.refresh();
        self.write_smoke_file();
    }

    fn find_change(&self, path: &str, kind: Option<ChangeKind>) -> Option<usize> {
        let cmp = &self.model.session()?.cmp;
        let mut changes = cmp.changes.iter().zip(&cmp.hidden);
        changes.position(|(change, hidden)| {
            !hidden && change.path() == path && kind.is_none_or(|kind| kind == change.kind)
        })
    }
}
