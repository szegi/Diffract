//! Selecting and copying text in the diff views.

use diffract_core::render::Line;
use diffract_core::{Session, Side};
use eframe::egui::{Event, Key, Modifiers, Pos2, Response, Ui};

use super::{DiffViews, Pane};
use crate::code::{SelectedPart, Selection, TextPos};
use crate::model::Model;

impl Pane {
    fn count(self, session: &Session) -> usize {
        match self {
            Pane::Inline => session.inline_count(),
            Pane::Split(_) => session.cmp.rows.len(),
        }
    }

    /// `None` where the other side has a line and this one does not.
    fn line(self, session: &Session, index: usize) -> Option<Line<'_>> {
        match self {
            Pane::Split(side) => session.line(index, side),
            Pane::Inline => {
                let at = session.inline_line(index)?;
                session.line(at.row, at.only.unwrap_or(Side::Right))
            }
        }
    }
}

impl DiffViews {
    /// Line numbers mean something else after a comparison.
    pub(super) fn has_selection(&self) -> bool {
        self.selection
            .is_some_and(|(_, selection)| !selection.is_empty())
    }

    pub(super) fn selected_part(
        &self,
        pane: Pane,
        index: usize,
        line: Line,
    ) -> Option<SelectedPart> {
        let (_, selection) = self.selection.filter(|(of, _)| *of == pane)?;
        selection.part_of(index, line.text.len())
    }

    pub(super) fn handle_selection(
        &mut self,
        ui: &Ui,
        response: &Response,
        session: &Session,
        pane: Pane,
        find: impl FnOnce(Pos2) -> TextPos,
    ) {
        let known = self.selection.filter(|(of, _)| *of == pane);
        let before = known.map_or(Selection::default(), |(_, selection)| selection);
        let mut selection = before;
        selection.follow_pointer(ui, response, |pointer| {
            let pos = find(pointer);
            let line = pane.line(session, pos.line);
            (pos, line.map_or("", |line| line.text))
        });
        let wants_all =
            |i: &mut eframe::egui::InputState| i.consume_key(Modifiers::COMMAND, Key::A);
        if response.has_focus() && ui.input_mut(wants_all) {
            selection = Selection::all(pane.count(session));
        }
        if selection != before {
            self.selection = Some((pane, selection));
        }
        let wants_copy = |i: &eframe::egui::InputState| i.events.contains(&Event::Copy);
        if response.has_focus() && ui.input(wants_copy) {
            if let Some(text) = self.text_of_selection(session) {
                ui.ctx().copy_text(text);
            }
        }
    }

    pub(super) fn selected_text(&self, model: &Model) -> Option<String> {
        self.text_of_selection(model.session()?)
    }

    fn text_of_selection(&self, session: &Session) -> Option<String> {
        let (pane, selection) = self.selection?;
        let mut text = String::new();
        for index in selection.lines(pane.count(session)) {
            let Some(line) = pane.line(session, index) else {
                continue;
            };
            if let Some(part) = selection.part_of(index, line.text.len()) {
                text.push_str(line.text.get(part.bytes).unwrap_or_default());
                if part.has_break {
                    text.push('\n');
                }
            }
        }
        (!text.is_empty()).then_some(text)
    }
}
