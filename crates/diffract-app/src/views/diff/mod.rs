//! The side-by-side and inline views of a comparison.

mod inline;
mod line;
mod select;
mod split;

use diffract_core::render::Line;
use diffract_core::Side;
use eframe::egui::{vec2, Align2, Color32, FontId, Rect, Response, Ui};

use crate::app::Action;
use crate::code::{describe_invisible, Selection};
use crate::model::{Model, View};
use crate::theme::{bold_font, code_font, palette, ui_font, CODE_SIZE, TINY_SIZE, UI_SIZE};
use crate::widgets::{side_color, RailMark, Scroll};

const HEAD: f32 = 34.0;
/// How long a difference is pointed out after jumping to it.
const FLASH_SECONDS: f64 = 0.9;

#[derive(Default)]
pub struct DiffViews {
    /// Both sides scroll down together, and sideways on their own.
    split_y: f64,
    split_x: diffract_core::Sides<f64>,
    inline: Scroll,
    /// A difference to jump to when a view is drawn next.
    reveal: Option<usize>,
    flash: Option<(usize, f64)>,
    /// Selected text, and the pane it is in.
    selection: Option<(Pane, Selection)>,
    /// The line a context menu was opened on.
    menu_line: Option<LineAt>,
}

/// Where text can be selected. The selection stays within one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pane {
    Inline,
    Split(Side),
}

/// A line under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LineAt {
    row: usize,
    side: Side,
}

impl DiffViews {
    pub fn reveal(&mut self, change: usize) {
        self.reveal = Some(change);
    }

    #[cfg(test)]
    pub fn is_scrolled_sideways(&self, view: View) -> bool {
        match view {
            View::Inline => self.inline.x > 0.0,
            _ => self.split_x.left > 0.0 && self.split_x.right > 0.0,
        }
    }

    /// Differences have other numbers in a new comparison. Returns whether
    /// one was about to be shown.
    pub fn forget_changes(&mut self) -> bool {
        self.selection = None;
        self.menu_line = None;
        self.flash = None;
        self.reveal.take().is_some()
    }

    pub fn show(&mut self, ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
        if model.settings.view == View::Inline {
            self.show_inline(ui, model, actions);
        } else {
            self.show_split(ui, model, actions);
        }
    }

    /// The change to jump to, once.
    fn take_reveal(&mut self, ui: &Ui) -> Option<usize> {
        let change = self.reveal.take()?;
        let now = ui.input(|i| i.time);
        self.flash = Some((change, now + FLASH_SECONDS));
        Some(change)
    }

    fn flash_strength(&mut self, ui: &Ui) -> Option<(usize, f32)> {
        let (change, end) = self.flash?;
        let left = end - ui.input(|i| i.time);
        if left <= 0.0 {
            self.flash = None;
            return None;
        }
        ui.ctx().request_repaint();
        Some((change, (left / FLASH_SECONDS) as f32))
    }

    /// What the mouse does on a line, the same in both views.
    fn handle_pointer(
        &mut self,
        response: &Response,
        at: Option<LineAt>,
        model: &Model,
        actions: &mut Vec<Action>,
    ) {
        let line = |at: LineAt| model.session()?.line(at.row, at.side);
        let owner = at.and_then(line).and_then(|line| line.owner.change());
        if let Some(change) = owner.and_then(|change| model.change_id(change)) {
            if response.clicked() {
                actions.push(Action::SelectHere(change));
            }
        }
        if let Some(line) = at.and_then(line) {
            explain_invisible(response, line);
        }
        if response.secondary_clicked() {
            self.menu_line = at;
        }
        let Some(line) = self.menu_line.and_then(line) else {
            return;
        };
        response.context_menu(|ui| {
            // The text is only put together when it is wanted: it can be long.
            if self.has_selection() && ui.button("Copy selection").clicked() {
                if let Some(text) = self.selected_text(model) {
                    actions.push(Action::Copy {
                        text,
                        message: "Selection copied".into(),
                    });
                }
            }
            if ui.button("Copy line").clicked() {
                actions.push(Action::Copy {
                    text: line.text.trim().to_string(),
                    message: "Line copied".into(),
                });
            }
            let change = line.owner.change();
            if let Some(change) = change.and_then(|change| model.change_id(change)) {
                if ui.button("Show in editors").clicked() {
                    actions.push(Action::OpenInEditors(change));
                }
            }
        });
    }
}

fn explain_invisible(response: &Response, line: Line) {
    if line.text.is_ascii() {
        return;
    }
    let notes = describe_invisible(line.text);
    if !notes.is_empty() {
        let response = response.clone();
        response.on_hover_text_at_pointer(notes.join("\n"));
    }
}

/// Where each listed difference is drawn, for the overview strip.
fn rail_marks<'m>(
    model: &'m Model,
    row_of: impl Fn(usize) -> Option<usize> + 'm,
) -> impl Iterator<Item = RailMark> + 'm {
    let changes = model.session().map_or(&[][..], |s| &s.cmp.changes);
    let selected = model.changes.selected();
    model.changes.visible().iter().filter_map(move |&change| {
        Some(RailMark {
            row: row_of(change)?,
            kind: changes.get(change)?.kind,
            is_selected: selected == Some(change),
        })
    })
}

fn char_width(ui: &Ui) -> f32 {
    ui.fonts_mut(|f| f.glyph_width(&code_font(CODE_SIZE), '0'))
}

/// The heading above a pane. Each part is a document or a word.
fn paint_heading(ui: &Ui, rect: Rect, model: &Model, sides: &[Side]) {
    let p = palette(ui);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, p.surface);
    let edge = eframe::egui::Stroke::new(1.0, p.line_soft);
    painter.hline(rect.x_range(), rect.bottom() - 0.5, edge);
    let mut at = rect.left_center() + vec2(12.0, 0.0);
    let mut write = |text: &str, font: FontId, color: Color32, gap: f32| {
        let end = painter.text(at, Align2::LEFT_CENTER, text, font, color);
        at.x = end.right() + gap;
    };
    for (index, side) in sides.iter().enumerate() {
        if index > 0 {
            write("to", ui_font(UI_SIZE), p.muted, 8.0);
        }
        write("■", ui_font(11.0), side_color(p, *side), 7.0);
        write(side.name(), bold_font(UI_SIZE), p.text, 8.0);
        if let Some(source) = &model.documents[*side].source {
            write(&source.name, ui_font(UI_SIZE), p.muted, 12.0);
        }
        let is_lined_up = model.session().is_some_and(|s| s.is_lined_up());
        if *side == Side::Right && is_lined_up {
            let note = "array items in the order of Original";
            write(note, ui_font(TINY_SIZE), p.accent, 12.0);
        }
    }
}
