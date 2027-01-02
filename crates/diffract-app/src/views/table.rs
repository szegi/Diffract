//! An array of objects as a table, one row per item.

use std::sync::Arc;

use diffract_core::table::{Arrangement, ArrayId, ArrayInfo, Cell, Row, RowStatus, SortBy, Table};
use diffract_core::with_big_stack;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    Align, Color32, ComboBox, Context, Frame, Layout, Margin, RichText, Stroke, StrokeKind,
    TextFormat, Ui,
};

use crate::app::Action;
use crate::code::append_text;
use crate::format::{count, counted};
use crate::model::labels::path_label;
use crate::model::{Comparison, Model};
use crate::task::{Poll, Task};
use crate::theme::{bold_font, code_font, palette, ui_font, Palette, SMALL_SIZE, TINY_SIZE};
use crate::widgets::text::{paint_line, paint_text, simple};
use crate::widgets::{
    grid, placeholder, share_width, small_note, switch, GridCell, GridSpec, Scroll, GRID_ROW,
};

const NUMBER_WIDTH: f32 = 92.0;
const FLASH_SECONDS: f64 = 0.9;

#[derive(Default)]
pub struct TableView {
    /// The array to show; another one when it does not exist.
    wanted: Option<ArrayId>,
    arrangement: Arrangement,
    loaded: Option<Loaded>,
    loading: Option<Loading>,
    /// Why there is no table.
    failed: Option<Failed>,
    scroll: Scroll,
    reveal: Option<usize>,
    /// A row to point out, and until when.
    flash: Option<(usize, f64)>,
}

struct Loading {
    source: Source,
    task: Task<Result<Option<Table>, String>>,
}

struct Failed {
    source: Source,
    reason: String,
}

struct Loaded {
    source: Source,
    table: Table,
    /// The rows in the order they are shown.
    order: Vec<usize>,
    arrangement: Arrangement,
}

/// What a table was made from.
#[derive(Clone)]
struct Source {
    comparison: Arc<Comparison>,
    id: ArrayId,
}

impl Source {
    fn matches(&self, comparison: &Arc<Comparison>, id: &ArrayId) -> bool {
        Arc::ptr_eq(&self.comparison, comparison) && self.id == *id
    }
}

impl TableView {
    #[cfg(test)]
    pub fn is_sorted(&self) -> bool {
        self.arrangement.sort.is_some()
    }

    #[cfg(test)]
    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    pub fn is_busy(&self, ctx: &Context) -> bool {
        let loading = self.loading.as_ref();
        loading.is_some_and(|loading| loading.task.is_noticed(ctx))
    }

    pub fn show_array(&mut self, id: ArrayId) {
        if self.wanted.as_ref() != Some(&id) {
            self.arrangement.sort = None;
            self.scroll = Scroll::default();
        }
        self.wanted = Some(id);
    }

    /// Show the row that holds a difference.
    pub fn reveal(&mut self, change: usize, model: &Model) {
        self.reveal = Some(change);
        if let Some(id) = array_of_change(change, model) {
            self.show_array(id);
        }
    }

    /// Differences have other numbers in a new comparison. Returns whether
    /// one was about to be shown.
    pub fn forget_changes(&mut self) -> bool {
        self.reveal.take().is_some()
    }

    /// Let go of the table, and of the comparison it was made from.
    pub fn unload(&mut self) {
        self.loaded = None;
        self.loading = None;
        self.failed = None;
    }

    pub fn show(&mut self, ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
        let Some(comparison) = model.comparison.as_ref().filter(|c| c.session().is_some()) else {
            return;
        };
        if comparison.arrays.listed.is_empty() {
            let text = "The table view shows lists of records, such as [{\"id\": 1, ...}, {\"id\": 2, ...}]. Neither document has one.";
            placeholder(ui, "No arrays of objects", text, &[]);
            return;
        }
        let info = self.current_array(comparison);
        self.load(ui, comparison, info.id());
        self.show_bar(ui, comparison, info, actions);
        let area = ui.available_rect_before_wrap();
        if let Some(failed) = &self.failed {
            placeholder(ui, "The table could not be made", &failed.reason, &[]);
            return;
        }
        ui.advance_cursor_after_rect(area);
        let Some(mut loaded) = self.loaded.take() else {
            return;
        };
        loaded.arrange(self.arrangement);
        self.scroll_to_change(ui, &loaded, area.height());
        self.show_grid(ui, area, &loaded, model, actions);
        self.loaded = Some(loaded);
    }

    fn current_array<'c>(&self, comparison: &'c Comparison) -> &'c ArrayInfo {
        let wanted = |info: &&ArrayInfo| Some(info.id()) == self.wanted;
        let found = comparison.arrays.listed.iter().find(wanted);
        found.unwrap_or(&comparison.arrays.listed[0])
    }

    /// Build the table in the background when it is not there yet. The old
    /// one stays on screen until then.
    fn load(&mut self, ui: &Ui, comparison: &Arc<Comparison>, id: ArrayId) {
        if let Some(loading) = &self.loading {
            match loading.task.poll() {
                Poll::Running => {}
                Poll::Failed => self.finish(Err("It stopped unexpectedly.".into())),
                Poll::Done(table) => self.finish(table),
            }
        }
        let has = |source: &Source| source.matches(comparison, &id);
        if self.failed.as_ref().is_some_and(|f| !has(&f.source)) {
            self.failed = None;
        }
        let is_there = self.loaded.as_ref().is_some_and(|l| has(&l.source));
        let is_coming = self.loading.as_ref().is_some_and(|l| has(&l.source));
        if is_there || is_coming || self.failed.is_some() {
            return;
        }
        let source = Source {
            comparison: comparison.clone(),
            id: id.clone(),
        };
        let comparison = comparison.clone();
        let task = Task::spawn(ui.ctx(), move || {
            with_big_stack(|| comparison.session()?.table(&id))
        });
        self.loading = Some(Loading { source, task });
    }

    fn finish(&mut self, table: Result<Option<Table>, String>) {
        let Some(Loading { source, .. }) = self.loading.take() else {
            return;
        };
        let reason = match table {
            Ok(Some(table)) => {
                self.loaded = Some(Loaded::new(source, table, self.arrangement));
                return;
            }
            Ok(None) => "This list is no longer in the documents.".into(),
            Err(error) => error,
        };
        self.loaded = None;
        self.failed = Some(Failed { source, reason });
    }

    fn scroll_to_change(&mut self, ui: &Ui, loaded: &Loaded, height: f32) {
        // Wait for the right table before looking for the row.
        let Some(change) = self.reveal.filter(|_| self.loading.is_none()) else {
            return;
        };
        self.reveal = None;
        let Some(row) = loaded.table.row_of_change(change) else {
            return;
        };
        if let Some(at) = loaded.order.iter().position(|index| *index == row) {
            self.scroll.reveal_row(height * 0.66, GRID_ROW, at);
            self.flash = Some((at, ui.input(|i| i.time) + FLASH_SECONDS));
        }
    }

    fn show_bar(
        &mut self,
        ui: &mut Ui,
        comparison: &Comparison,
        info: &ArrayInfo,
        actions: &mut Vec<Action>,
    ) {
        let p = palette(ui);
        bar_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Array").color(p.muted));
                let code = |text: String| RichText::new(text).font(code_font(SMALL_SIZE));
                ComboBox::from_id_salt("array")
                    .width(260.0)
                    .height(420.0)
                    .selected_text(code(array_label(info)))
                    .show_ui(ui, |ui| {
                        for other in &comparison.arrays.listed {
                            let is_current = other.id() == info.id();
                            let label = code(array_label(other));
                            if ui.selectable_label(is_current, label).clicked() {
                                actions.push(Action::ShowArray(other.id()));
                            }
                        }
                        let (listed, total) =
                            (comparison.arrays.listed.len(), comparison.arrays.total);
                        if listed < total {
                            let (listed, total) = (count(listed), count(total));
                            let text = format!("The largest {listed} of {total} lists");
                            small_note(ui, &text);
                        }
                    })
                    .response
                    .accessible_name("Array");
                ui.add_space(8.0);
                if switch(ui, &mut self.arrangement.changed_only, "Changed rows only").changed() {
                    self.scroll.y = 0.0;
                }
                if let Some(loaded) = &self.loaded {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        show_counts(ui, &loaded.table);
                    });
                }
            });
        });
        ui.add_space(-ui.spacing().item_spacing.y);
    }

    fn show_grid(
        &mut self,
        ui: &Ui,
        area: eframe::egui::Rect,
        loaded: &Loaded,
        model: &Model,
        actions: &mut Vec<Action>,
    ) {
        let table = &loaded.table;
        let columns = table.columns.len();
        let width = share_width(area.width() - NUMBER_WIDTH - 12.0, columns, 150.0, 220.0);
        let mut widths = vec![width; columns + 1];
        widths[0] = NUMBER_WIDTH;
        let spec = GridSpec {
            id: ui.scope_id().with("table"),
            widths: &widths,
            rows: loaded.order.len(),
        };
        let flash = self.flash(ui);
        // The table of an earlier comparison stays until the new one is made.
        let source = &loaded.source.comparison;
        let current = model.comparison.as_ref();
        let is_current = current.is_some_and(|c| c.has_same_changes(source));
        let painter = CellPainter {
            palette: palette(ui),
            selected: model.changes.selected().filter(|_| is_current),
            flash,
            sort: self.arrangement.sort,
        };
        let shown = grid(ui, area, &mut self.scroll, &spec, |cell| {
            match cell.place.row {
                None => painter.head(cell, table),
                Some(row) => painter.body(cell, &table.rows[loaded.order[row]]),
            }
        });
        let Some(place) = shown.hovered else {
            return;
        };
        let clicked = shown.clicked().is_some();
        let Some(row) = place.row else {
            if let Some(column) = place.column.checked_sub(1) {
                let hint = format!("Sort by {}", table.columns[column]);
                shown.show_hand().response.on_hover_text_at_pointer(hint);
                if clicked {
                    self.sort_by(column);
                }
            }
            return;
        };
        let row = &table.rows[loaded.order[row]];
        let cell = place.column.checked_sub(1).map(|column| &row.cells[column]);
        let change = cell.and_then(|cell| cell.change).or(row.change);
        if clicked {
            actions.extend(change.map(|change| Action::SelectHere(source.change_id(change))));
        }
        let hint = match cell {
            None => Some("Original row / Modified row".to_string()),
            Some(cell) => cell_hint(cell),
        };
        if let Some(hint) = hint {
            shown.response.on_hover_text_at_pointer(hint);
        }
    }

    /// Ascending, then descending, then in the documents' order again.
    fn sort_by(&mut self, column: usize) {
        self.arrangement.sort = match self.arrangement.sort {
            Some(sort) if sort.column == column && sort.descending => None,
            Some(sort) if sort.column == column => Some(SortBy {
                column,
                descending: true,
            }),
            _ => Some(SortBy {
                column,
                descending: false,
            }),
        };
        self.scroll.y = 0.0;
    }

    fn flash(&mut self, ui: &Ui) -> Option<(usize, f32)> {
        let (row, end) = self.flash?;
        let left = end - ui.input(|i| i.time);
        if left <= 0.0 {
            self.flash = None;
            return None;
        }
        ui.ctx().request_repaint();
        Some((row, (left / FLASH_SECONDS) as f32))
    }
}

impl Loaded {
    fn new(source: Source, table: Table, arrangement: Arrangement) -> Loaded {
        Loaded {
            source,
            order: table.arrange(arrangement),
            table,
            arrangement,
        }
    }

    fn arrange(&mut self, how: Arrangement) {
        if how != self.arrangement {
            self.order = self.table.arrange(how);
            self.arrangement = how;
        }
    }
}

/// The frame of the bar above a grid.
pub fn bar_frame(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.surface)
        .inner_margin(Margin::symmetric(12, 7))
}

/// The deepest listed array whose items contain a difference.
fn array_of_change(change: usize, model: &Model) -> Option<ArrayId> {
    let comparison = model.comparison.as_ref()?;
    let change = comparison.session()?.cmp.changes.get(change)?;
    let holds = |array: &Option<String>, path: &Option<String>| {
        let (array, path) = (array.as_ref()?, path.as_ref()?);
        let rest = path.strip_prefix(array.as_str())?;
        rest.starts_with('[').then_some(array.len())
    };
    let depth = |info: &ArrayInfo| {
        holds(&info.left_path, &change.left_path).max(holds(&info.right_path, &change.right_path))
    };
    let arrays = comparison.arrays.listed.iter();
    let holders = arrays.filter_map(|info| Some((depth(info)?, info)));
    holders.max_by_key(|(depth, _)| *depth).map(|(_, i)| i.id())
}

fn array_label(info: &ArrayInfo) -> String {
    let name = match (&info.left_path, &info.right_path) {
        (None, right) => {
            let path = right.as_deref().unwrap_or("");
            format!("{} in Modified", path_label(path))
        }
        (Some(left), Some(right)) if left != right => {
            format!("{} → {}", path_label(left), path_label(right))
        }
        (Some(left), _) => path_label(left).to_string(),
    };
    let size = |n: Option<usize>| n.map_or("–".to_string(), count);
    let rows = if info.left == info.right {
        counted(info.left.unwrap_or(0), "row", "rows")
    } else {
        format!("{} → {} rows", size(info.left), size(info.right))
    };
    format!("{name}  ({rows})")
}

fn show_counts(ui: &mut Ui, table: &Table) {
    let p = palette(ui);
    if table.truncated_columns {
        let text = format!("first {} columns", table.columns.len());
        ui.label(RichText::new(text).size(SMALL_SIZE).color(p.muted));
    }
    let kinds = [
        (RowStatus::Moved, "moved", p.moved),
        (RowStatus::Removed, "removed", p.rem),
        (RowStatus::Added, "added", p.add),
        (RowStatus::Changed, "changed", p.modified),
    ];
    for (status, word, color) in kinds {
        let n = table.count(status);
        if n > 0 {
            let text = format!("{} {word}", count(n));
            ui.label(RichText::new(text).size(SMALL_SIZE).color(color));
        }
    }
    let rows = counted(table.rows.len(), "row", "rows");
    ui.label(RichText::new(rows).size(SMALL_SIZE).color(p.muted));
}

fn cell_hint(cell: &Cell) -> Option<String> {
    let text = |value: &Option<String>| value.clone().unwrap_or("missing".into());
    if cell.change.is_some() {
        return Some(format!("{}  →  {}", text(&cell.left), text(&cell.right)));
    }
    const FITS: usize = 18;
    let value = cell.current()?;
    (value.chars().count() > FITS).then(|| value.to_string())
}

struct CellPainter<'t> {
    palette: &'t Palette,
    selected: Option<usize>,
    flash: Option<(usize, f32)>,
    sort: Option<SortBy>,
}

impl CellPainter<'_> {
    fn head(&self, cell: &GridCell, table: &Table) {
        let p = self.palette;
        let fill = if cell.is_hovered && cell.place.column > 0 {
            p.hover
        } else {
            p.surface
        };
        cell.painter.rect_filled(cell.rect, 0.0, fill);
        let Some(column) = cell.place.column.checked_sub(1) else {
            paint_text(
                cell.painter,
                cell.inner,
                "#",
                bold_font(SMALL_SIZE),
                p.muted,
            );
            return;
        };
        let mut name = simple(&table.columns[column], bold_font(SMALL_SIZE), p.muted);
        if let Some(sort) = self.sort.filter(|sort| sort.column == column) {
            let arrow = if sort.descending { "  ↓" } else { "  ↑" };
            name.append(arrow, 0.0, TextFormat::simple(ui_font(10.0), p.accent));
        }
        paint_line(cell.painter, cell.inner, name);
    }

    fn body(&self, cell: &GridCell, row: &Row) {
        let p = self.palette;
        let color = match row.status {
            RowStatus::Same => None,
            RowStatus::Changed => Some(p.modified),
            RowStatus::Added => Some(p.add),
            RowStatus::Removed => Some(p.rem),
            RowStatus::Moved => Some(p.moved),
        };
        cell.painter.rect_filled(cell.rect, 0.0, p.bg);
        if let RowStatus::Added | RowStatus::Removed = row.status {
            let fill = p.tint(color.unwrap_or(p.bg));
            cell.painter.rect_filled(cell.rect, 0.0, fill);
        }
        let is_selected = |change: Option<usize>| change.is_some() && change == self.selected;
        if is_selected(row.change) {
            cell.painter.rect_filled(cell.rect, 0.0, p.selected);
        }
        if let Some((_, strength)) = self.flash.filter(|f| Some(f.0) == cell.place.row) {
            let glow = p.mark(p.accent).gamma_multiply(strength);
            cell.painter.rect_filled(cell.rect, 0.0, glow);
        }
        match cell.place.column.checked_sub(1) {
            None => self.number(cell, row, color),
            Some(column) => {
                let value = &row.cells[column];
                self.value(cell, row.status, value, is_selected(value.change));
            }
        }
    }

    fn number(&self, cell: &GridCell, row: &Row, color: Option<Color32>) {
        let shown = |row: Option<usize>| row.map_or("–".to_string(), |row| count(row + 1));
        let (left, right) = (shown(row.left), shown(row.right));
        let text = match row.status {
            RowStatus::Added => format!("+ {right}"),
            RowStatus::Removed => format!("− {left}"),
            RowStatus::Moved => format!("{left} → {right}"),
            _ if left == right => left,
            _ => format!("{left} / {right}"),
        };
        if let Some(color) = color {
            let edge = cell.rect.with_max_x(cell.rect.left() + 3.0);
            cell.painter.rect_filled(edge, 0.0, color);
        }
        let color = color.unwrap_or(self.palette.faint);
        let font = code_font(11.0);
        let galley = cell.painter.layout_no_wrap(text, font, color);
        let at =
            cell.inner.right_center() - eframe::egui::vec2(galley.size().x, galley.size().y / 2.0);
        cell.painter.galley(at, galley, color);
    }

    fn value(&self, cell: &GridCell, status: RowStatus, value: &Cell, is_selected: bool) {
        let p = self.palette;
        let font = code_font(SMALL_SIZE);
        let is_changed =
            value.change.is_some() && !matches!(status, RowStatus::Added | RowStatus::Removed);
        if !is_changed {
            let shown = match status {
                RowStatus::Removed => value.left.as_deref(),
                RowStatus::Added => value.right.as_deref(),
                _ => value.current(),
            };
            let color = if shown.is_some() { p.text } else { p.faint };
            paint_text(cell.painter, cell.inner, shown.unwrap_or("–"), font, color);
            return;
        }
        cell.painter.rect_filled(cell.rect, 0.0, p.tint(p.modified));
        let edge = match () {
            () if is_selected => Some(Stroke::new(2.0, p.accent)),
            () if cell.is_hovered => Some(Stroke::new(1.0, p.modified)),
            () => None,
        };
        if let Some(edge) = edge {
            cell.painter
                .rect_stroke(cell.rect, 0.0, edge, StrokeKind::Inside);
        }
        paint_line(cell.painter, cell.inner, old_and_new(p, value));
    }
}

fn old_and_new(p: &Palette, value: &Cell) -> LayoutJob {
    let font = code_font(SMALL_SIZE);
    let mut job = LayoutJob::default();
    if let Some(old) = &value.left {
        let mut format = TextFormat::simple(font.clone(), p.rem);
        format.strikethrough = Stroke::new(1.0, p.rem.gamma_multiply(0.6));
        append_text(&mut job, old, &format);
    }
    if value.left.is_some() && value.right.is_some() {
        let format = TextFormat::simple(ui_font(TINY_SIZE), p.faint);
        job.append("  →  ", 0.0, format);
    }
    if let Some(new) = &value.right {
        append_text(&mut job, new, &TextFormat::simple(font, p.add));
    }
    job
}
