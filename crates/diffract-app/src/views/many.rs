//! The Original compared with several documents at once.

use diffract_core::many::{compare_many, Cell, Matrix, Row, Target};
use diffract_core::{with_big_stack, ChangeKind, Side};
use eframe::egui::{
    vec2, Align, Color32, Context, FontId, Frame, Label, Layout, Margin, RichText, Stroke,
    StrokeKind, Ui,
};

use super::table::bar_frame;
use crate::app::{Action, ManyAction};
use crate::format::{count, counted};
use crate::model::labels::{kind_label, path_label};
use crate::model::Model;
use crate::task::{Poll, Task};
use crate::theme::{bold_font, code_font, palette, ui_font, Palette, SMALL_SIZE};
use crate::widgets::text::{paint_path, paint_text};
use crate::widgets::{
    button, grid, placeholder, share_width, side_dot, small_note, switch, GridCell, GridSpec,
    Scroll,
};

#[derive(Default)]
pub struct ManyView {
    targets: Vec<Target>,
    result: Option<Result<Matrix, String>>,
    task: Option<Task<Result<Matrix, String>>>,
    /// The targets or the documents changed since `task` started.
    is_stale: bool,
    only_disagreeing: bool,
    /// Rows of the matrix that are listed.
    listed: Vec<usize>,
    scroll: Scroll,
}

impl ManyView {
    #[cfg(test)]
    pub fn is_loading(&self) -> bool {
        self.task.is_some()
    }

    #[cfg(test)]
    pub fn has_result(&self) -> bool {
        matches!(self.result, Some(Ok(_)))
    }

    pub fn target(&self, index: usize) -> Option<&Target> {
        self.targets.get(index)
    }

    pub fn add(&mut self, name: &str, text: String) {
        let mut names =
            std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name} ({n})")));
        let is_free = |name: &String| !self.targets.iter().any(|t| t.name == *name);
        let name = names.find(is_free).unwrap_or_default();
        self.targets.push(Target { name, text });
        self.forget_result();
    }

    pub fn remove(&mut self, index: usize) {
        self.targets.remove(index);
        self.forget_result();
    }

    /// The columns no longer fit the targets.
    fn forget_result(&mut self) {
        self.result = None;
        self.is_stale = true;
    }

    /// Compare again when the view is shown next.
    pub fn refresh(&mut self) {
        self.is_stale = true;
    }

    pub fn is_busy(&self, ctx: &Context) -> bool {
        self.task.as_ref().is_some_and(|task| task.is_noticed(ctx))
    }

    fn update(&mut self, ctx: &Context, model: &Model) {
        match self.task.as_ref().map(Task::poll) {
            Some(Poll::Running) => return,
            Some(Poll::Done(result)) => {
                self.task = None;
                if !self.is_stale {
                    self.result = Some(result);
                    self.list_rows();
                }
            }
            Some(Poll::Failed) => {
                self.task = None;
                self.result = Some(Err("The comparison failed unexpectedly".into()));
            }
            None => {}
        }
        let baseline = &model.documents.left;
        if !self.is_stale || self.targets.is_empty() || baseline.is_blank() {
            return;
        }
        self.is_stale = false;
        let (text, targets) = (baseline.text().to_string(), self.targets.clone());
        // The field filter belongs to the diff views.
        let options = model.settings.options.to_core(&Default::default());
        self.task = Some(Task::spawn(ctx, move || {
            with_big_stack(|| compare_many(&text, &targets, &options)).and_then(|result| result)
        }));
    }

    fn list_rows(&mut self) {
        let Some(Ok(matrix)) = &self.result else {
            self.listed.clear();
            return;
        };
        let is_listed = |row: &Row| !self.only_disagreeing || disagrees(matrix, row);
        let rows = matrix.rows.iter().enumerate();
        self.listed = rows
            .filter(|(_, row)| is_listed(row))
            .map(|(index, _)| index)
            .collect();
    }

    pub fn show(&mut self, ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
        self.update(ui.ctx(), model);
        self.show_bar(ui, model, actions);
        if self.targets.is_empty() {
            let text = "Add the files to compare, for example the same API response from dev, staging and prod. Each difference from the Original gets a row, and each file a column, so you can see which fields differ where.";
            let title = "Compare the Original with several documents";
            if placeholder(ui, title, text, &["Add files…"]).is_some() {
                actions.push(Action::Many(ManyAction::PickFiles));
            }
            return;
        }
        if model.documents.left.is_blank() {
            let text = "Put the baseline document in the Original editor.";
            placeholder(ui, "The Original is empty", text, &[]);
            return;
        }
        match &self.result {
            None => {}
            Some(Err(error)) => {
                placeholder(ui, error, "", &[]);
            }
            Some(Ok(matrix)) if self.listed.is_empty() => {
                let (title, text) = if matrix.rows.is_empty() {
                    (
                        "No differences",
                        "Every target matches the Original with the current options.",
                    )
                } else {
                    (
                        "The targets agree everywhere",
                        "Every target differs from the Original in the same way.",
                    )
                };
                placeholder(ui, title, text, &[]);
            }
            Some(Ok(matrix)) => {
                let columns = Columns {
                    matrix,
                    names: self.targets.iter().map(|t| t.name.as_str()).collect(),
                    baseline: model.documents.left.name(Side::Left),
                    listed: &self.listed,
                };
                columns.show(ui, &mut self.scroll, actions);
            }
        }
    }

    fn show_bar(&mut self, ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
        let p = palette(ui);
        bar_frame(p).show(ui, |ui| {
            const SWITCH: f32 = 220.0;
            ui.horizontal(|ui| {
                let room = vec2(ui.available_width() - SWITCH, 26.0);
                let wrapped = Layout::left_to_right(Align::Center).with_main_wrap(true);
                ui.allocate_ui_with_layout(room, wrapped, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    side_dot(ui, Side::Left);
                    ui.label(RichText::new("Baseline").color(p.muted));
                    let name = model.documents.left.name(Side::Left);
                    ui.label(RichText::new(name).font(bold_font(13.0)));
                    for index in 0..self.targets.len() {
                        self.show_target(ui, index, actions);
                    }
                    if button(ui, "Add files…").clicked() {
                        actions.push(Action::Many(ManyAction::PickFiles));
                    }
                    let hint = "Add the Modified document as a target";
                    if button(ui, "Add Modified").on_hover_text(hint).clicked() {
                        actions.push(Action::Many(ManyAction::AddModified));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = "Only where targets disagree";
                    if switch(ui, &mut self.only_disagreeing, label).changed() {
                        self.scroll.y = 0.0;
                        self.list_rows();
                    }
                });
            });
            if let Some(Ok(matrix)) = &self.result {
                show_limits(ui, matrix);
            }
        });
        ui.add_space(-ui.spacing().item_spacing.y);
    }

    fn show_target(&self, ui: &mut Ui, index: usize, actions: &mut Vec<Action>) {
        let p = palette(ui);
        let name = &self.targets[index].name;
        let status = match &self.result {
            Some(Ok(matrix)) => matrix.targets.get(index),
            _ => None,
        };
        let error = status.and_then(|status| status.as_ref().err());
        let edge = if error.is_some() { p.rem } else { p.line };
        let frame = Frame::new()
            .fill(p.raised)
            .stroke(Stroke::new(1.0, edge))
            .corner_radius(8)
            .inner_margin(Margin::symmetric(8, 1));
        let (text, color) = match status {
            None => (String::new(), p.muted),
            Some(Err(_)) => ("invalid JSON".into(), p.rem),
            Some(Ok(counts)) => {
                let text = counted(counts.total(), "difference", "differences");
                (text, p.muted)
            }
        };
        let (name_width, width) = target_width(ui, name, &text);
        // A frame does not go to the next line by itself.
        if ui.available_size_before_wrap().x < width {
            ui.end_row();
        }
        let shown = frame.show(ui, |ui| {
            let title = RichText::new(name.as_str()).font(bold_font(SMALL_SIZE));
            ui.scope(|ui| {
                ui.set_max_width(name_width);
                ui.add(Label::new(title).truncate());
            });
            if !text.is_empty() {
                let text = RichText::new(text).size(SMALL_SIZE).color(color);
                ui.add(Label::new(text).extend());
            }
            let close = ui.small_button("×").on_hover_text("Remove");
            if close.accessible_name(format!("Remove {name}")).clicked() {
                actions.push(Action::Many(ManyAction::Remove(index)));
            }
        });
        if let Some(error) = error {
            shown.response.on_hover_text(error);
        }
    }
}

/// The room for a target's name in the bar, and for all of the target.
fn target_width(ui: &Ui, name: &str, status: &str) -> (f32, f32) {
    const LONGEST_NAME: f32 = 260.0;
    /// The margins, the gaps and the button.
    const OTHERS: f32 = 64.0;
    let width = |text: &str, font: FontId| {
        let text = ui
            .painter()
            .layout_no_wrap(text.into(), font, Color32::WHITE);
        text.size().x.ceil()
    };
    let name = width(name, bold_font(SMALL_SIZE)).min(LONGEST_NAME) + 1.0;
    (name, name + width(status, ui_font(SMALL_SIZE)) + OTHERS)
}

/// What the matrix leaves out.
fn show_limits(ui: &mut Ui, matrix: &Matrix) {
    let p = palette(ui);
    if matrix.truncated {
        let rows = count(matrix.rows.len());
        small_note(ui, &format!("Only the first {rows} rows are listed."));
    }
    if !matrix.rule_errors.is_empty() {
        let text = format!("Not understood: {}", matrix.rule_errors.join("; "));
        ui.label(RichText::new(text).size(SMALL_SIZE).color(p.rem));
    }
}

/// The valid targets do not all have the same value here.
fn disagrees(matrix: &Matrix, row: &Row) -> bool {
    let cells = row.cells.iter().zip(&matrix.targets);
    let mut valid = cells.filter(|(_, target)| target.is_ok());
    let look = |cell: &Option<Cell>| cell.as_ref().map(|c| (c.kind, c.text.clone(), c.full));
    let Some((first, _)) = valid.next() else {
        return false;
    };
    let first = look(first);
    valid.any(|(cell, _)| look(cell) != first)
}

/// The grid: path, baseline value, and a column for each target.
struct Columns<'m> {
    matrix: &'m Matrix,
    names: Vec<&'m str>,
    baseline: &'m str,
    listed: &'m [usize],
}

impl Columns<'_> {
    fn show(&self, ui: &mut Ui, scroll: &mut Scroll, actions: &mut Vec<Action>) {
        let area = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(area);
        // Sizes between these limits, in proportion to the room.
        let room = area.width() - 12.0;
        let share = room / (self.names.len() as f32 + 2.4);
        let mut widths = vec![(share * 1.4).clamp(220.0, 320.0), share.clamp(140.0, 220.0)];
        let left = room - widths[0] - widths[1];
        let target = share_width(left, self.names.len(), 150.0, 230.0);
        widths.resize(self.names.len() + 2, target);
        let spec = GridSpec {
            id: ui.scope_id().with("many"),
            widths: &widths,
            rows: self.listed.len(),
        };
        let p = palette(ui);
        let shown = grid(ui, area, scroll, &spec, |cell| self.paint(p, cell));
        let Some(place) = shown.hovered else {
            return;
        };
        let Some(row) = place.row else {
            return;
        };
        let row = &self.matrix.rows[self.listed[row]];
        let hint = match place.column {
            0 => path_label(&row.path).to_string(),
            1 => row.baseline.clone().unwrap_or("missing".into()),
            column => {
                let target = column - 2;
                let Some(cell) = &row.cells[target] else {
                    return;
                };
                if shown.clicked().is_some() {
                    actions.push(Action::Many(ManyAction::OpenPair {
                        target,
                        path: row.path.clone(),
                    }));
                }
                format!(
                    "{}: {}\nClick to open this pair side by side.",
                    kind_label(cell.kind),
                    cell_text(cell)
                )
            }
        };
        let response = if place.column > 1 {
            shown.show_hand().response
        } else {
            shown.response
        };
        response.on_hover_text_at_pointer(hint);
    }

    fn paint(&self, p: &Palette, cell: &GridCell) {
        let column = cell.place.column;
        let Some(row) = cell.place.row else {
            cell.painter.rect_filled(cell.rect, 0.0, p.surface);
            let name = match column {
                0 => "Path",
                1 => self.baseline,
                _ => self.names[column - 2],
            };
            paint_text(
                cell.painter,
                cell.inner,
                name,
                bold_font(SMALL_SIZE),
                p.muted,
            );
            return;
        };
        let row = &self.matrix.rows[self.listed[row]];
        cell.painter.rect_filled(cell.rect, 0.0, p.bg);
        let code = code_font(SMALL_SIZE);
        let quiet = |text: &str| {
            paint_text(cell.painter, cell.inner, text, ui_font(SMALL_SIZE), p.faint);
        };
        match column {
            0 => paint_path(
                cell.painter,
                cell.inner,
                path_label(&row.path),
                code,
                p.text,
            ),
            1 => match &row.baseline {
                Some(value) => {
                    paint_text(cell.painter, cell.inner, value, code, p.text);
                }
                None => quiet("missing"),
            },
            _ if self.matrix.targets[column - 2].is_err() => quiet("–"),
            _ => match &row.cells[column - 2] {
                None => quiet("same"),
                Some(value) => paint_difference(p, cell, value),
            },
        }
    }
}

fn paint_difference(p: &Palette, cell: &GridCell, value: &Cell) {
    let color = p.kind(value.kind);
    cell.painter.rect_filled(cell.rect, 0.0, p.tint(color));
    if cell.is_hovered {
        let edge = Stroke::new(1.0, p.faint);
        cell.painter
            .rect_stroke(cell.rect, 0.0, edge, StrokeKind::Inside);
    }
    let (font, color) = if value.kind == ChangeKind::Removed {
        (ui_font(SMALL_SIZE), p.rem)
    } else {
        (code_font(SMALL_SIZE), p.text)
    };
    paint_text(cell.painter, cell.inner, cell_text(value), font, color);
}

fn cell_text(cell: &Cell) -> &str {
    match cell.kind {
        ChangeKind::Removed => "removed",
        _ => cell.text.as_deref().unwrap_or(""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(name: &str, text: &str) -> Target {
        Target {
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn finds_rows_where_targets_disagree() {
        let targets = [
            target("a", r#"{"x": 2, "y": 2}"#),
            target("b", r#"{"x": 2, "y": 3}"#),
            target("broken", "{"),
        ];
        let matrix = compare_many(r#"{"x": 1, "y": 1}"#, &targets, &Default::default()).unwrap();
        let found: Vec<bool> = matrix.rows.iter().map(|r| disagrees(&matrix, r)).collect();
        assert_eq!(found, [false, true]);
    }

    #[test]
    fn long_values_that_differ_at_the_end_disagree() {
        let text = |v: u32| format!(r#"{{"x": {{"t": "{}", "v": {v}}}}}"#, "a".repeat(400));
        let matrix = |b: u32| {
            let targets = [target("a", &text(1)), target("b", &text(b))];
            compare_many("{}", &targets, &Default::default()).unwrap()
        };
        let (same, other) = (matrix(1), matrix(2));
        assert!(!disagrees(&same, &same.rows[0]));
        assert!(disagrees(&other, &other.rows[0]));
    }

    #[test]
    fn targets_with_the_same_name_are_told_apart() {
        let mut view = ManyView::default();
        for _ in 0..3 {
            view.add("dev.json", String::new());
        }
        let names: Vec<_> = view.targets.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["dev.json", "dev.json (2)", "dev.json (3)"]);
    }
}
