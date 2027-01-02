use diffract_core::Side;
use eframe::egui::{Context, Key, Modifiers, Popup};

use super::{Action, App, DocumentAction};
use crate::model::View;

impl App {
    /// Keys that work wherever the focus is.
    pub(super) fn handle_shortcuts(&mut self, ctx: &Context, actions: &mut Vec<Action>) {
        let command = Modifiers::COMMAND;
        let command_shift = command | Modifiers::SHIFT;
        let mut has_find = false;
        ctx.input_mut(|i| {
            let views = [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
            ];
            for (key, view) in views.into_iter().zip(View::ALL) {
                if i.consume_key(command, key) {
                    actions.push(Action::SetView(view));
                }
            }
            // The ones with more modifiers come first, because the others
            // match them as well.
            let open_right = Action::Document(Side::Right, DocumentAction::Open);
            let shortcuts = [
                (Modifiers::SHIFT, Key::F7, Action::Step(-1)),
                (Modifiers::NONE, Key::F7, Action::Step(1)),
                (Modifiers::ALT, Key::ArrowUp, Action::Step(-1)),
                (Modifiers::ALT, Key::ArrowDown, Action::Step(1)),
                (command_shift, Key::O, open_right),
                (command, Key::O, Action::OpenHere),
                (command_shift, Key::F, Action::FormatBoth),
                (command, Key::Comma, Action::ToggleOptions),
            ];
            for (modifiers, key, action) in shortcuts {
                if i.consume_key(modifiers, key) {
                    actions.push(action);
                }
            }
            has_find = i.consume_key(command, Key::F);
        });
        // Text fields have an undo of their own.
        if ctx.memory(|m| m.focused().is_none()) {
            ctx.input_mut(|i| {
                if i.consume_key(command_shift, Key::Z) || i.consume_key(command, Key::Y) {
                    actions.push(Action::Redo(None));
                } else if i.consume_key(command, Key::Z) {
                    actions.push(Action::Undo(None));
                }
            });
        }
        if has_find && self.model.settings.view == View::Large && self.large.is_viewing() {
            self.large.focus_search();
        } else if has_find {
            self.toolbar.focus_filter();
        }
        let is_free = !Popup::is_any_open(ctx) && ctx.memory(|m| m.focused().is_none());
        if self.are_options_open && is_free && ctx.input(|i| i.key_pressed(Key::Escape)) {
            actions.push(Action::ToggleOptions);
        }
    }
}
