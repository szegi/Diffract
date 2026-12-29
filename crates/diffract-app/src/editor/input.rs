//! Keyboard, clipboard and input methods.

use eframe::egui::{Event, ImeEvent, Key, Modifiers, Ui};

use super::commands::Motion;
use super::layout::Metrics;
use super::{Editor, ROW};

impl Editor {
    /// Handle this frame's events. Returns whether the text changed.
    pub(super) fn handle_events(&mut self, ui: &Ui, metrics: &Metrics, look: &Page) -> bool {
        let events = ui.input(|i| i.filtered_events(&look.filter));
        let mut changed = false;
        for event in events {
            changed |= match event {
                Event::Text(text) if text != "\n" && text != "\r" => self.type_text(&text),
                Event::Paste(text) => {
                    self.history.end_typing();
                    self.type_text(&normalize(&text))
                }
                Event::Copy => {
                    self.copy(ui);
                    false
                }
                Event::Cut => {
                    self.copy(ui);
                    !self.cursor.is_empty() && self.delete(Motion::Right)
                }
                Event::Ime(event) => self.compose(event),
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => self.press(key, modifiers, metrics, look),
                _ => false,
            };
        }
        changed
    }

    fn type_text(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        self.insert(text);
        true
    }

    fn copy(&self, ui: &Ui) {
        if !self.cursor.is_empty() {
            ui.ctx().copy_text(self.selected_text().to_string());
        }
    }

    fn compose(&mut self, event: ImeEvent) -> bool {
        match event {
            ImeEvent::Preedit { text, .. } => {
                self.composing = text;
                false
            }
            ImeEvent::Commit(text) => {
                self.composing.clear();
                self.type_text(&text)
            }
            _ => false,
        }
    }

    fn press(&mut self, key: Key, held: Modifiers, metrics: &Metrics, look: &Page) -> bool {
        if let Some(motion) = motion(key, held) {
            self.go(motion, held.shift);
            return false;
        }
        let rows = (look.height / ROW) as isize - 1;
        match key {
            Key::ArrowUp if !held.alt => self.go_rows(-1, held.shift, metrics),
            Key::ArrowDown if !held.alt => self.go_rows(1, held.shift, metrics),
            Key::PageUp => self.go_rows(-rows, held.shift, metrics),
            Key::PageDown => self.go_rows(rows, held.shift, metrics),
            Key::A if held.command => self.select_all(),
            Key::Z if held.command && !held.shift => return self.undo(),
            Key::Z | Key::Y if held.command => return self.redo(),
            Key::Enter if !held.command => return self.type_text("\n"),
            Key::Tab if !held.command && !held.shift => return self.type_text(look.indent),
            Key::Backspace if by_word(held) => return self.delete(Motion::WordLeft),
            Key::Backspace => return self.delete(Motion::Left),
            Key::Delete if by_word(held) => return self.delete(Motion::WordRight),
            Key::Delete if !held.shift => return self.delete(Motion::Right),
            _ => {}
        }
        false
    }

    fn go_rows(&mut self, rows: isize, selecting: bool, metrics: &Metrics) {
        self.history.end_typing();
        let head = self.cursor.head;
        let line = self.buffer.line_of(head);
        let start = self.buffer.line_range(line).start;
        let x = match self.wanted_x {
            Some(x) => f64::from(x),
            None => metrics.x_of(self.buffer.line(line), head - start),
        };
        let head = match line.checked_add_signed(rows) {
            None => 0,
            Some(target) if target >= self.buffer.line_count() => self.buffer.len(),
            Some(target) => {
                let start = self.buffer.line_range(target).start;
                start + metrics.byte_at(self.buffer.line(target), x)
            }
        };
        self.move_head(head, selecting);
        self.wanted_x = Some(x as f32);
    }
}

/// What the keys need to know about the editor on screen.
pub(super) struct Page<'l> {
    pub height: f32,
    /// What Tab inserts.
    pub indent: &'l str,
    pub filter: eframe::egui::EventFilter,
}

/// The editor works with `\n` only.
fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn by_word(held: Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        held.alt
    } else {
        held.ctrl
    }
}

fn motion(key: Key, held: Modifiers) -> Option<Motion> {
    let on_mac = cfg!(target_os = "macos");
    Some(match key {
        Key::ArrowLeft if on_mac && held.command => Motion::LineStart,
        Key::ArrowRight if on_mac && held.command => Motion::LineEnd,
        Key::ArrowUp if on_mac && held.command => Motion::DocumentStart,
        Key::ArrowDown if on_mac && held.command => Motion::DocumentEnd,
        Key::ArrowLeft if by_word(held) => Motion::WordLeft,
        Key::ArrowRight if by_word(held) => Motion::WordRight,
        Key::ArrowLeft => Motion::Left,
        Key::ArrowRight => Motion::Right,
        Key::Home if held.command => Motion::DocumentStart,
        Key::End if held.command => Motion::DocumentEnd,
        Key::Home => Motion::LineStart,
        Key::End => Motion::LineEnd,
        _ => return None,
    })
}
