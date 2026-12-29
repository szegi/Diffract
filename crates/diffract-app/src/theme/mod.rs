//! Colours, fonts and the look of the standard widgets.

mod fonts;
mod palette;

use eframe::egui::{
    self, style::WidgetVisuals, Color32, Context, CornerRadius, FontFamily, FontId, Shadow, Stroke,
    TextStyle, Theme, Ui,
};

pub use palette::Palette;

pub const UI_SIZE: f32 = 13.0;
pub const SMALL_SIZE: f32 = 12.0;
pub const TINY_SIZE: f32 = 11.5;
pub const CODE_SIZE: f32 = 12.5;

const SEMIBOLD: &str = "semibold";

pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts::definitions());
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| restyle(style, Palette::of_theme(theme)));
    }
}

pub fn palette(ui: &Ui) -> &'static Palette {
    Palette::of_theme(ui.ctx().theme())
}

pub fn ui_font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn code_font(size: f32) -> FontId {
    FontId::monospace(size)
}

fn restyle(style: &mut egui::Style, p: &Palette) {
    style.text_styles = [
        (TextStyle::Small, ui_font(TINY_SIZE)),
        (TextStyle::Body, ui_font(UI_SIZE)),
        (TextStyle::Button, ui_font(UI_SIZE)),
        (TextStyle::Heading, bold_font(17.0)),
        (TextStyle::Monospace, code_font(SMALL_SIZE)),
    ]
    .into();
    let spacing = &mut style.spacing;
    spacing.item_spacing = egui::vec2(6.0, 6.0);
    spacing.button_padding = egui::vec2(9.0, 4.0);
    spacing.interact_size = egui::vec2(24.0, 24.0);
    spacing.menu_margin = egui::Margin::same(5);
    spacing.combo_width = 60.0;
    spacing.scroll = egui::style::ScrollStyle::solid();
    spacing.scroll.bar_width = 7.0;
    style.interaction.selectable_labels = false;
    style.interaction.tooltip_delay = 0.5;

    let visuals = &mut style.visuals;
    visuals.override_text_color = None;
    visuals.panel_fill = p.surface;
    visuals.window_fill = p.surface;
    visuals.window_stroke = Stroke::new(1.0, p.line);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.popup_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if p.is_dark { 110 } else { 40 }),
    };
    visuals.extreme_bg_color = p.bg;
    visuals.text_edit_bg_color = Some(p.bg);
    visuals.faint_bg_color = p.raised;
    visuals.hyperlink_color = p.accent;
    visuals.error_fg_color = p.rem;
    visuals.weak_text_color = Some(p.muted);
    visuals.selection.bg_fill = p.text_selection;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);

    let look = |fill: Color32, edge: Color32, text: Color32| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, edge),
        corner_radius: CornerRadius::same(7),
        fg_stroke: Stroke::new(1.0, text),
        expansion: 0.0,
    };
    visuals.widgets.noninteractive = look(p.surface, p.line, p.text);
    visuals.widgets.inactive = look(p.raised, p.line, p.text);
    visuals.widgets.hovered = look(p.hover, p.line, p.text);
    visuals.widgets.active = look(p.hover, p.accent, p.text);
    visuals.widgets.open = look(p.hover, p.line, p.text);
}
