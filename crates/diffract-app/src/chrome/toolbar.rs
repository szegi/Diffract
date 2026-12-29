use diffract_core::Side;
use eframe::egui::{
    vec2, Align, ComboBox, Frame, Id, Key, Layout, Margin, Popup, Response, RichText, Sense,
    Stroke, Ui,
};

use crate::app::{Action, Export};
use crate::model::{FilterMode, Model, View};
use crate::theme::{bold_font, palette, ui_font, SMALL_SIZE, UI_SIZE};
use crate::widgets::{paint_logo, tabs, text_field, Icon, ToolButton};

/// Below this width the buttons have no labels.
const ROOM_FOR_LABELS: f32 = 1400.0;

#[derive(Default)]
pub struct Toolbar {
    wants_filter_focus: bool,
}

pub struct ToolbarState {
    pub are_options_open: bool,
}

const VIEWS: [(View, &str, &str); 6] = [
    (View::Edit, "Edit", "Edit both documents (Ctrl+1)"),
    (View::Split, "Side by side", "Side-by-side diff (Ctrl+2)"),
    (View::Inline, "Inline", "Inline diff (Ctrl+3)"),
    (
        View::Table,
        "Table",
        "Arrays of objects as a table (Ctrl+4)",
    ),
    (
        View::Many,
        "Many",
        "Compare the Original with several files (Ctrl+5)",
    ),
    (
        View::Large,
        "Large files",
        "Compare huge record files straight from disk (Ctrl+6)",
    ),
];

impl Toolbar {
    pub fn focus_filter(&mut self) {
        self.wants_filter_focus = true;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        model: &mut Model,
        state: &ToolbarState,
        actions: &mut Vec<Action>,
    ) {
        let p = palette(ui);
        let shows_labels = ui.available_width() >= ROOM_FOR_LABELS;
        let frame = Frame::new()
            .fill(p.surface)
            .inner_margin(Margin::symmetric(12, 7));
        let shown = frame.show(ui, |ui| {
            let row = vec2(ui.available_width(), 30.0);
            let centered = Layout::left_to_right(Align::Center);
            ui.allocate_ui_with_layout(row, centered, |ui| {
                ui.set_min_size(row);
                ui.spacing_mut().item_spacing.x = 8.0;
                let (logo, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                paint_logo(ui.painter(), logo.center(), p);
                if shows_labels {
                    ui.label(RichText::new("Diffract").font(bold_font(14.0)));
                }
                if let Some(view) = tabs(ui, &VIEWS, model.settings.view, ui_font(UI_SIZE)) {
                    actions.push(Action::SetView(view));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    show_right(ui, shows_labels, actions);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        self.show_filter(ui, model, actions);
                        ui.spacing_mut().item_spacing.x = 2.0;
                        show_tools(ui, model, state, shows_labels, actions);
                    });
                });
            });
        });
        let edge = shown.response.rect;
        ui.painter().hline(
            edge.x_range(),
            edge.bottom() - 0.5,
            Stroke::new(1.0, p.line),
        );
    }

    fn show_filter(&mut self, ui: &mut Ui, model: &mut Model, actions: &mut Vec<Action>) {
        let p = palette(ui);
        let is_on = !model.filter_query.trim().is_empty();
        let edge = if is_on { p.accent } else { p.line };
        let frame = Frame::new()
            .fill(p.bg)
            .stroke(Stroke::new(1.0, edge))
            .corner_radius(9)
            .inner_margin(Margin::symmetric(6, 1));
        frame.show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            let color = if is_on { p.accent } else { p.muted };
            Icon::Filter.paint(ui.painter(), icon.center(), color);
            let id = Id::unique("field filter");
            let room = (ui.available_width() - 330.0).clamp(90.0, 230.0);
            let field = text_field(&mut model.filter_query, "Show only fields matching…")
                .id(id)
                .frame(Frame::NONE)
                .desired_width(room);
            let field = ui
                .add(field)
                .on_hover_text("Show only fields whose name or value contains this text (Ctrl+F)");
            if std::mem::take(&mut self.wants_filter_focus) {
                field.request_focus();
                select_all(ui, id, &model.filter_query);
            }
            if field.changed() {
                actions.push(Action::FilterEdited { is_typing: true });
            }
            if field.lost_focus() {
                if ui.input(|i| i.key_pressed(Key::Enter)) {
                    actions.push(Action::FilterEdited { is_typing: false });
                } else if is_on && ui.input(|i| i.key_pressed(Key::Escape)) {
                    actions.push(Action::ClearFilter);
                }
            }
            if is_on
                && ui
                    .small_button("×")
                    .on_hover_text("Clear the filter")
                    .clicked()
            {
                actions.push(Action::ClearFilter);
            }
            ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
            ui.visuals_mut().widgets.inactive.weak_bg_fill = p.bg;
            let mode = model.settings.filter_mode;
            ComboBox::from_id_salt("filter mode")
                .selected_text(RichText::new(mode.label()).size(SMALL_SIZE))
                .show_ui(ui, |ui| {
                    for mode in FilterMode::ALL {
                        let current = &mut model.settings.filter_mode;
                        if ui.selectable_value(current, mode, mode.label()).changed() {
                            actions.push(Action::FilterEdited { is_typing: false });
                        }
                    }
                })
                .response
                .accessible_name("Look in");
        });
    }
}

fn select_all(ui: &Ui, id: Id, text: &str) {
    use eframe::egui::text::{CCursor, CCursorRange, CharIndex};
    use eframe::egui::text_edit::TextEditState;
    let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
    let end = CCursor::new(CharIndex(text.chars().count()));
    let all = CCursorRange::two(CCursor::default(), end);
    state.cursor.set_char_range(Some(all));
    state.store(ui.ctx(), id);
}

fn tool(ui: &mut Ui, icon: Icon, label: &str, shows_label: bool) -> Response {
    ToolButton {
        icon,
        label,
        shows_label,
        is_open: false,
        badge: 0,
    }
    .show(ui)
}

fn show_tools(
    ui: &mut Ui,
    model: &Model,
    state: &ToolbarState,
    shows_labels: bool,
    actions: &mut Vec<Action>,
) {
    let options = ToolButton {
        icon: Icon::Options,
        label: "Options",
        shows_label: shows_labels,
        is_open: state.are_options_open,
        badge: model.settings.options.changed_count(),
    };
    let options = options.show(ui);
    if options
        .on_hover_text("Comparison options (Ctrl+,)")
        .clicked()
    {
        actions.push(Action::ToggleOptions);
    }
    let rest = [
        (
            Icon::Swap,
            "Swap",
            "Swap Original and Modified",
            Action::Swap,
        ),
        (
            Icon::Sample,
            "Sample",
            "Load example documents",
            Action::LoadSample,
        ),
        (
            Icon::Clear,
            "Clear",
            "Empty both documents",
            Action::ClearBoth,
        ),
    ];
    for (icon, label, hint, action) in rest {
        if tool(ui, icon, label, shows_labels)
            .on_hover_text(hint)
            .clicked()
        {
            actions.push(action);
        }
    }
}

fn show_right(ui: &mut Ui, shows_labels: bool, actions: &mut Vec<Action>) {
    ui.spacing_mut().item_spacing.x = 2.0;
    let theme = tool(ui, Icon::Theme, "Switch theme", false);
    if theme.on_hover_text("Switch light and dark theme").clicked() {
        actions.push(Action::ToggleTheme);
    }
    let export = tool(ui, Icon::Export, "Export", shows_labels);
    let export = export.on_hover_text("Copy or save the result");
    Popup::menu(&export).show(|ui| {
        ui.set_min_width(220.0);
        let groups: [&[(&str, Export)]; 3] = [
            &[
                ("Copy as JSON Patch", Export::CopyPatch),
                ("Save JSON Patch…", Export::SavePatch),
                ("Save diff as text…", Export::SaveDiff),
                ("Save report (Markdown)…", Export::SaveReport),
            ],
            &[("Copy changed paths", Export::CopyPaths)],
            &[
                ("Copy Original as shown", Export::CopyShown(Side::Left)),
                ("Copy Modified as shown", Export::CopyShown(Side::Right)),
                ("Save Original as shown…", Export::SaveShown(Side::Left)),
                ("Save Modified as shown…", Export::SaveShown(Side::Right)),
            ],
        ];
        for (index, group) in groups.into_iter().enumerate() {
            if index > 0 {
                ui.separator();
            }
            for (label, export) in group {
                if ui.button(*label).clicked() {
                    actions.push(Action::Export(*export));
                }
            }
        }
    });
}
