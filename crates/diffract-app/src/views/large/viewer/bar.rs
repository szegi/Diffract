//! The row of controls above the files.

use diffract_bigfile::Query;
use eframe::egui::{Id, Key, RichText, Ui};

use crate::theme::palette;
use crate::widgets::{button, chip, primary_button, text_field};

/// What was asked for in the bar.
pub(super) enum Request {
    Close,
    Search(Query),
    StopSearch,
    /// To the next hit, or back.
    Step {
        forward: bool,
    },
    /// Counted from 1.
    GoToLine(u64),
    /// Compare the fields of the record that is shown.
    CompareRecord,
}

/// What the bar needs to know about the files.
pub(super) struct BarState<'s> {
    pub is_searching: bool,
    pub has_hits: bool,
    /// The key of the record that is pointed out.
    pub record: Option<&'s str>,
}

#[derive(Default)]
pub(super) struct Bar {
    text: String,
    is_regex: bool,
    match_case: bool,
    line: String,
    error: Option<String>,
    /// What was searched for last.
    searched: Option<(String, bool, bool)>,
    wants_focus: bool,
}

impl Bar {
    pub fn focus(&mut self) {
        self.wants_focus = true;
    }

    /// Forget the last search, because the files are others now.
    pub fn reset(&mut self) {
        self.searched = None;
    }

    pub fn show(&mut self, ui: &mut Ui, state: &BarState) -> Option<Request> {
        let mut request = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if button(ui, "Back to comparing").clicked() {
                request = Some(Request::Close);
            }
            self.show_search(ui, state, &mut request);
            self.show_line(ui, &mut request);
            if let Some(key) = state.record {
                ui.label(RichText::new(format!("Record {key}")).color(palette(ui).muted));
                if button(ui, "Compare fields").clicked() {
                    request = Some(Request::CompareRecord);
                }
            }
        });
        if let Some(error) = &self.error {
            ui.label(RichText::new(error).color(palette(ui).rem));
        }
        request
    }

    fn show_search(&mut self, ui: &mut Ui, state: &BarState, request: &mut Option<Request>) {
        let field = text_field(&mut self.text, "Find in the whole file").id(Id::unique("find"));
        let field = ui.add(field.desired_width(220.0));
        if std::mem::take(&mut self.wants_focus) {
            field.request_focus();
        }
        let text = palette(ui).text;
        let case = chip(ui, "", "Match case", text, self.match_case);
        if case.clicked() {
            self.match_case = !self.match_case;
        }
        let regex = chip(ui, "", "Regex", text, self.is_regex);
        if regex.clicked() {
            self.is_regex = !self.is_regex;
        }
        if state.is_searching {
            if button(ui, "Stop").clicked() {
                *request = Some(Request::StopSearch);
            }
        } else if primary_button(ui, "Find").clicked() {
            *request = self.find();
        }
        ui.add_enabled_ui(state.has_hits, |ui| {
            for (label, forward) in [("Previous", false), ("Next", true)] {
                if button(ui, label).clicked() {
                    *request = Some(Request::Step { forward });
                }
            }
        });
        let (is_enter, shift) = ui.input(|i| (i.key_pressed(Key::Enter), i.modifiers.shift));
        if field.lost_focus() && is_enter {
            let is_same = self.searched.as_ref() == Some(&self.wanted());
            *request = if is_same && state.has_hits {
                Some(Request::Step { forward: !shift })
            } else {
                self.find()
            };
            self.wants_focus = true;
        }
    }

    fn show_line(&mut self, ui: &mut Ui, request: &mut Option<Request>) {
        let field = text_field(&mut self.line, "Go to line").desired_width(90.0);
        let field = ui.add(field);
        if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            let digits: String = self.line.chars().filter(char::is_ascii_digit).collect();
            *request = digits.parse().ok().map(Request::GoToLine);
        }
    }

    fn wanted(&self) -> (String, bool, bool) {
        (self.text.clone(), self.is_regex, self.match_case)
    }

    fn find(&mut self) -> Option<Request> {
        self.error = None;
        if self.text.is_empty() {
            return None;
        }
        match Query::new(&self.text, self.is_regex, self.match_case) {
            Ok(query) => {
                self.searched = Some(self.wanted());
                Some(Request::Search(query))
            }
            Err(error) => {
                self.error = Some(format!("This pattern can't be used: {error}"));
                None
            }
        }
    }

    #[cfg(test)]
    pub fn fill(&mut self, text: &str) {
        self.text = text.into();
    }
}
