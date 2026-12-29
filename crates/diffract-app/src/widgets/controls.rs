//! Buttons, switches and other small controls.

use diffract_core::Side;
use eframe::egui::{
    pos2, vec2, Align2, Button, Color32, CornerRadius, FontId, Rect, Response, RichText, Role,
    Sense, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo,
};

use super::icon::{Icon, ICON_SIZE};
use crate::theme::{bold_font, palette, ui_font, Palette, SMALL_SIZE, TINY_SIZE, UI_SIZE};

pub fn button(ui: &mut Ui, label: &str) -> Response {
    ui.add(Button::new(label))
}

pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    let p = palette(ui);
    let text = RichText::new(label)
        .font(bold_font(UI_SIZE))
        .color(p.accent_ink);
    ui.add(Button::new(text).fill(p.accent).stroke(Stroke::NONE))
}

/// A quiet button that is only text until it is pointed at.
pub fn mini_button(ui: &mut Ui, label: &str) -> Response {
    let text = RichText::new(label).size(SMALL_SIZE);
    ui.add(
        Button::new(text)
            .frame_when_inactive(false)
            .corner_radius(6)
            .min_size(vec2(0.0, 24.0)),
    )
}

pub fn link_button(ui: &mut Ui, label: &str) -> Response {
    let text = RichText::new(label).color(palette(ui).accent);
    ui.add(Button::new(text).frame_when_inactive(false))
}

/// A toolbar button: an icon, and a label when there is room.
pub struct ToolButton<'l> {
    pub icon: Icon,
    pub label: &'l str,
    pub shows_label: bool,
    pub is_open: bool,
    /// A small number behind the label; 0 shows none.
    pub badge: usize,
}

impl ToolButton<'_> {
    pub fn show(self, ui: &mut Ui) -> Response {
        let p = palette(ui);
        let font = ui_font(UI_SIZE);
        let painter = ui.painter();
        let label = painter.layout_no_wrap(self.label.to_string(), font, Color32::PLACEHOLDER);
        let label_width = if self.shows_label {
            label.size().x + 6.0
        } else {
            0.0
        };
        let badge_width = if self.badge > 0 { 22.0 } else { 0.0 };
        let size = vec2(ICON_SIZE + 14.0 + label_width + badge_width, 30.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let is_active = self.is_open || response.hovered() || response.has_focus();
        let color = if is_active { p.text } else { p.muted };
        if is_active {
            ui.painter().rect_filled(rect, 8, p.hover);
        }
        focus_ring(ui, rect, 8, &response);
        let icon_at = pos2(rect.left() + 7.0 + ICON_SIZE / 2.0, rect.center().y);
        self.icon.paint(ui.painter(), icon_at, color);
        if self.shows_label {
            let at = pos2(
                icon_at.x + ICON_SIZE / 2.0 + 6.0,
                rect.center().y - label.size().y / 2.0,
            );
            ui.painter().galley(at, label, color);
        }
        if self.badge > 0 {
            let at = pos2(rect.right() - 15.0, rect.center().y);
            let badge = Rect::from_center_size(at, vec2(18.0, 16.0));
            ui.painter().rect_filled(badge, 8, p.accent);
            let font = bold_font(11.0);
            ui.painter()
                .text(at, Align2::CENTER_CENTER, self.badge, font, p.accent_ink);
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), self.label));
        response
    }
}

/// An on/off switch with its label.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let p = palette(ui);
    let track = vec2(28.0, 16.0);
    let gap = if label.is_empty() { 0.0 } else { 9.0 };
    let room = (ui.available_width() - track.x - gap).max(40.0);
    let font = ui_font(UI_SIZE);
    let text = ui.painter().layout(label.to_string(), font, p.text, room);
    let size = vec2(track.x + gap + text.size().x, text.size().y.max(22.0));
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let shape = Rect::from_center_size(pos2(rect.left() + track.x / 2.0, rect.center().y), track);
    let slide = ui.ctx().animate_bool_responsive(response.id, *on);
    let fill = p.line.lerp_to_gamma(p.accent, slide);
    ui.painter().rect_filled(shape, 8, fill);
    let knob = pos2(shape.left() + 8.0 + slide * 12.0, shape.center().y);
    let knob_color = p.muted.lerp_to_gamma(p.accent_ink, slide);
    ui.painter().circle_filled(knob, 5.5, knob_color);
    focus_ring(ui, shape.expand(2.0), 10, &response);
    let at = pos2(shape.right() + gap, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, p.text);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, *on, label));
    response
}

/// Exclusive choices side by side. Returns the one that was clicked.
pub fn tabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    choices: &[(T, &str, &str)],
    current: T,
    font: FontId,
) -> Option<T> {
    let p = palette(ui);
    let mut picked = None;
    let texts: Vec<_> = choices
        .iter()
        .map(|(_, label, _)| {
            let label = label.to_string();
            ui.painter()
                .layout_no_wrap(label, font.clone(), Color32::PLACEHOLDER)
        })
        .collect();
    let width: f32 = texts.iter().map(|text| text.size().x + 20.0).sum();
    let height = font.size + 15.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width + 4.0, height), Sense::hover());
    let edge = Stroke::new(1.0, p.line);
    ui.painter().rect(rect, 9, p.bg, edge, StrokeKind::Inside);
    let mut left = rect.left() + 2.0;
    for ((value, label, hint), text) in choices.iter().zip(texts) {
        let size = vec2(text.size().x + 20.0, height - 4.0);
        let tab = Rect::from_min_size(pos2(left, rect.top() + 2.0), size);
        left = tab.right();
        let id = ui.scope_id().with(("tab", label));
        let response = ui.interact(tab, id, Sense::click()).on_hover_text(*hint);
        let is_current = *value == current;
        if is_current {
            ui.painter()
                .rect(tab, 7, p.raised, edge, StrokeKind::Inside);
        }
        focus_ring(ui, tab, 7, &response);
        let is_lit = is_current || response.hovered();
        let color = if is_lit { p.text } else { p.muted };
        let at = tab.center() - text.size() / 2.0;
        ui.painter().galley(at, text, color);
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Tab, enabled, is_current, *label));
        if response.clicked() {
            picked = Some(*value);
        }
    }
    picked
}

/// A count with a label that can be pressed to filter by it.
pub fn chip(ui: &mut Ui, count: &str, label: &str, color: Color32, is_pressed: bool) -> Response {
    let p = palette(ui);
    let painter = ui.painter();
    let count_text = painter.layout_no_wrap(count.to_string(), bold_font(SMALL_SIZE), color);
    let text_color = if is_pressed { p.text } else { p.muted };
    let label_text = painter.layout_no_wrap(label.to_string(), ui_font(SMALL_SIZE), text_color);
    let gap = if count.is_empty() { 0.0 } else { 5.0 };
    let width = count_text.size().x + gap + label_text.size().x + 18.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 25.0), Sense::click());
    let fill = match () {
        () if is_pressed => p.raised,
        () if response.hovered() => p.hover,
        () => Color32::TRANSPARENT,
    };
    let edge = if is_pressed { p.faint } else { p.line };
    let edge = Stroke::new(1.0, edge);
    ui.painter().rect(rect, 12, fill, edge, StrokeKind::Inside);
    focus_ring(ui, rect, 12, &response);
    let middle = rect.center().y;
    let at = pos2(rect.left() + 9.0, middle - count_text.size().y / 2.0);
    let label_at = pos2(
        at.x + count_text.size().x + gap,
        middle - label_text.size().y / 2.0,
    );
    ui.painter().galley(at, count_text, color);
    ui.painter().galley(label_at, label_text, text_color);
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        let name = format!("{count} {label}");
        WidgetInfo::selected(Role::Button, enabled, is_pressed, name.trim())
    });
    response
}

/// The coloured square that stands for a document.
pub fn side_dot(ui: &mut Ui, side: Side) {
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 2, side_color(palette(ui), side));
}

pub fn side_color(p: &Palette, side: Side) -> Color32 {
    match side {
        Side::Left => p.rem,
        Side::Right => p.add,
    }
}

/// A single-line text field with a hint.
pub fn text_field<'t>(text: &'t mut String, hint: &str) -> TextEdit<'t> {
    TextEdit::singleline(text)
        .hint_text(hint)
        .margin(eframe::egui::Margin::symmetric(8, 4))
        .align(eframe::egui::Align2::LEFT_CENTER)
}

pub fn small_note(ui: &mut Ui, text: &str) {
    let color = palette(ui).muted;
    ui.label(RichText::new(text).size(TINY_SIZE).color(color));
}

/// A message in the middle of an empty view, with buttons below it. Returns
/// the index of a clicked button.
pub fn placeholder(ui: &mut Ui, title: &str, text: &str, buttons: &[&str]) -> Option<usize> {
    let p = palette(ui);
    let mut clicked = None;
    let width = 440.0_f32.min(ui.available_width() - 40.0);
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() / 2.0 - 90.0).max(20.0));
        ui.set_max_width(width);
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(RichText::new(title).font(bold_font(17.0)));
        ui.add_space(2.0);
        if !text.is_empty() {
            ui.label(RichText::new(text).color(p.muted).line_height(Some(20.0)));
        }
        ui.add_space(6.0);
        for (index, label) in buttons.iter().enumerate() {
            let response = if index == 0 {
                primary_button(ui, label)
            } else {
                button(ui, label)
            };
            if response.clicked() {
                clicked = Some(index);
            }
        }
    });
    clicked
}

pub(super) fn focus_ring(
    ui: &Ui,
    rect: Rect,
    radius: impl Into<CornerRadius>,
    response: &Response,
) {
    if response.has_focus() {
        let ring = Stroke::new(1.5, palette(ui).accent);
        ui.painter()
            .rect_stroke(rect, radius, ring, StrokeKind::Inside);
    }
}
