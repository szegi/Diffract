//! Carrying out actions.

use diffract_core::Side;
use eframe::egui::{Context, Theme};
use eframe::Frame;

use super::comparing::Pause;
use super::replacing::Direction;
use super::{Action, App, DocumentAction, LargeAction, ManyAction};
use crate::model::labels::path_label;
use crate::model::{ChangeId, Document, OptionSettings, View};
use crate::settings::{TableArray, ThemeChoice};

impl App {
    pub(super) fn apply(&mut self, ctx: &Context, frame: &Frame, action: Action) {
        match action {
            Action::SetView(view) => self.set_view(view),

            Action::Select(change) => self.select_and_show(self.model.index_of(change)),
            Action::SelectHere(change) => {
                if let Some(change) = self.model.index_of(change) {
                    self.select(change);
                }
            }
            Action::Step(steps) => self.select_and_show(self.model.changes.neighbour(steps)),
            Action::SelectFirst => {
                self.select_and_show(self.model.changes.visible().first().copied());
            }
            Action::SelectLast => {
                self.select_and_show(self.model.changes.visible().last().copied());
            }
            Action::OpenInEditors(change) => self.show_in(View::Edit, change),
            Action::ShowInDiff(change) => self.show_in(View::Split, change),
            Action::ToggleGroup(group) => self.toggle_group(group),
            Action::ListChanged => {
                self.model.refresh_changes();
                if let Some(change) = self.model.changes.selected() {
                    self.sidebar.reveal(change);
                }
            }

            Action::Document(side, action) => self.document_action(ctx, frame, side, action),
            Action::FormatBoth => {
                for side in Side::BOTH {
                    self.document_action(ctx, frame, side, DocumentAction::Format);
                }
            }
            Action::GoToError(side) => self.go_to_error(side),
            Action::OpenHere => self.files.open(ctx, frame, self.focused_side),
            Action::Swap => self.swap(ctx),
            Action::ClearBoth => self.clear_both(ctx),
            Action::LoadSample => self.load_sample(ctx),
            Action::Export(what) => self.export(ctx, frame, what),

            Action::ToggleOptions => self.are_options_open = !self.are_options_open,
            Action::ToggleTheme => self.toggle_theme(ctx),
            Action::OptionsEdited { is_typing } => {
                let pause = if is_typing {
                    Pause::Typing
                } else {
                    Pause::None
                };
                self.compare(ctx, pause);
            }
            Action::RestoreDefaults => {
                self.model.settings.options = OptionSettings::default();
                self.compare(ctx, Pause::None);
            }
            Action::IgnorePath(path) => {
                self.model.settings.options.ignore_path(&path);
                self.toasts.show(format!("Ignoring {}", path_label(&path)));
                self.compare(ctx, Pause::None);
            }
            Action::SortArray(rule) => {
                let options = &mut self.model.settings.options;
                options.sort_array(&rule.path, &rule.field);
                self.are_options_open = true;
                let array = match rule.path.as_str() {
                    "" => "the root array",
                    path => path,
                };
                let by = match rule.field.as_str() {
                    "" => String::new(),
                    field => format!(" by {field}"),
                };
                self.toasts.show(format!("Sorting {array}{by}"));
                self.compare(ctx, Pause::None);
            }
            Action::FilterEdited { is_typing } => self.edit_filter(ctx, is_typing),
            Action::ClearFilter => {
                self.model.filter_query.clear();
                self.compare(ctx, Pause::None);
            }

            Action::ShowArray(id) => {
                self.model.settings.table_array = Some(TableArray::from(&id));
                self.table.show_array(id);
            }
            Action::Many(action) => self.many_action(ctx, frame, action),
            Action::Large(action) => self.large_action(ctx, frame, action),
            Action::Copy { text, message } => {
                ctx.copy_text(text);
                self.toasts.show(message);
            }
            Action::Close(choice) => self.answer_closing(ctx, frame, choice),
            Action::Tell(message) => self.toasts.show(message),
            Action::Undo(side) => self.go_to_replaced(ctx, Direction::Back, side),
            Action::Redo(side) => self.go_to_replaced(ctx, Direction::Forth, side),
        }
    }

    fn show_in(&mut self, view: View, change: ChangeId) {
        if let Some(change) = self.model.index_of(change) {
            self.model.settings.view = view;
            self.select_and_show(Some(change));
        }
    }

    fn toggle_group(&mut self, group: usize) {
        let mode = self.model.settings.list_mode;
        let comparison = self.model.comparison.clone();
        if let Some(session) = comparison.as_ref().and_then(|c| c.session()) {
            self.model.changes.toggle_group(group, session, mode);
        }
    }

    fn toggle_theme(&mut self, ctx: &Context) {
        let theme = match ctx.theme() {
            Theme::Dark => ThemeChoice::Light,
            Theme::Light => ThemeChoice::Dark,
        };
        self.model.settings.theme = Some(theme);
        ctx.set_theme(self.model.settings.theme_preference());
    }

    fn edit_filter(&mut self, ctx: &Context, is_typing: bool) {
        // The filter shapes the diff views; the editors always hold the full
        // text.
        let has_filter = !self.model.filter_query.trim().is_empty();
        if has_filter && self.model.settings.view == View::Edit {
            self.set_view(View::Split);
        }
        let pause = if is_typing {
            Pause::Typing
        } else {
            Pause::None
        };
        self.compare(ctx, pause);
    }

    fn many_action(&mut self, ctx: &Context, frame: &Frame, action: ManyAction) {
        match action {
            ManyAction::PickFiles => self.files.open_targets(ctx, frame),
            ManyAction::Remove(index) => self.many.remove(index),
            ManyAction::OpenPair { target, path } => self.open_pair(ctx, target, path),
            ManyAction::AddModified => {
                let document: &Document = &self.model.documents.right;
                if document.is_blank() {
                    self.toasts.show("The Modified document is empty");
                } else {
                    let name = document.name(Side::Right);
                    self.many.add(name, document.text().to_string());
                }
            }
        }
    }

    fn large_action(&mut self, ctx: &Context, frame: &Frame, action: LargeAction) {
        match action {
            LargeAction::PickFile(side) => self.files.pick_large(ctx, frame, side),
            LargeAction::Start => {
                if let Err(message) = self.large.start(ctx, &self.model) {
                    self.toasts.show(message);
                }
            }
            LargeAction::Cancel => self.large.cancel(),
            LargeAction::SaveReport => {
                if let Some(outcome) = self.large.outcome().cloned() {
                    self.save_large_report(ctx, frame, outcome);
                }
            }
            LargeAction::View(side) => {
                if let Err(message) = self.large.view_files(ctx, side) {
                    self.toasts.show(message);
                }
            }
            LargeAction::ViewSample(index) => {
                if let Err(message) = self.large.view_record(ctx, index) {
                    self.toasts.show(message);
                }
            }
            LargeAction::CloseViewer => self.large.close_viewer(),
            LargeAction::OpenSample(index) => {
                if let Some(outcome) = self.large.outcome().cloned() {
                    self.open_sample(ctx, &outcome, index);
                }
            }
        }
    }
}
