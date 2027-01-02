//! What a comparison of large files found.

use diffract_core::huge::{FieldCount, FileSummary, Outcome, RecordStatus, Sample, SampleChange};
use diffract_core::{ChangeKind, Side};
use eframe::egui::text::LayoutJob;
use eframe::egui::{vec2, Color32, CursorIcon, Rect, RichText, ScrollArea, Sense, TextFormat, Ui};

use super::form::{card, notice};
use super::{ResultList, FIRST_RECORDS, MORE_RECORDS};
use crate::app::{Action, LargeAction};
use crate::code::append_text;
use crate::format::{bytes, count};
use crate::model::labels::{kind_label, path_label};
use crate::theme::{bold_font, code_font, palette, ui_font, Palette, SMALL_SIZE, TINY_SIZE};
use crate::widgets::text::{paint_line, paint_path, simple};
use crate::widgets::{button, chip, mini_button, small_note, text_field};

const MOST_FIELDS: usize = 200;
const LIST_HEIGHT: f32 = 520.0;

impl ResultList {
    pub(super) fn show(&mut self, ui: &mut Ui, outcome: &Outcome, actions: &mut Vec<Action>) {
        show_tiles(ui, outcome);
        let warnings = warnings(outcome);
        if !warnings.is_empty() {
            notice(ui, palette(ui).modified, &warnings.join("\n"));
        }
        ui.columns(2, |columns| {
            heading(&mut columns[0], "Fields that differ");
            show_fields(&mut columns[0], &outcome.fields);
            self.show_records(&mut columns[1], outcome, actions);
        });
    }

    fn show_records(&mut self, ui: &mut Ui, outcome: &Outcome, actions: &mut Vec<Action>) {
        heading(ui, "Records");
        ui.horizontal_wrapped(|ui| {
            self.show_chips(ui, outcome);
            let search = text_field(&mut self.search, "Find a key").desired_width(150.0);
            if ui.add(search).changed() {
                self.limit = FIRST_RECORDS;
            }
        });
        let search = self.search.trim().to_lowercase();
        let is_listed = |sample: &Sample| {
            self.status.is_none_or(|status| status == sample.status)
                && (search.is_empty() || sample.key.to_lowercase().contains(&search))
        };
        let samples = outcome.samples.iter().enumerate();
        let listed: Vec<_> = samples.filter(|(_, s)| is_listed(s)).collect();
        let list = ScrollArea::vertical()
            .id_salt("records")
            .max_height(LIST_HEIGHT);
        list.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (index, sample) in listed.iter().take(self.limit) {
                if let Some(action) = show_sample(ui, *index, sample) {
                    actions.push(Action::Large(action));
                }
            }
            if listed.is_empty() {
                small_note(ui, "No records match.");
            }
            let left = listed.len().saturating_sub(self.limit);
            if left > 0 && button(ui, &format!("Show more ({} left)", count(left))).clicked() {
                self.limit += MORE_RECORDS;
            }
        });
        let (kept, all) = (outcome.samples.len(), outcome.counts.differences());
        if (kept as u64) < all {
            let text = format!(
                "{} of {} differences are listed here. The full report has all of them.",
                count(kept),
                count(all)
            );
            small_note(ui, &text);
        }
    }

    fn show_chips(&mut self, ui: &mut Ui, outcome: &Outcome) {
        let p = palette(ui);
        let all = [None].into_iter();
        for status in all.chain(RecordStatus::ALL.map(Some)) {
            let (n, label, color) = match status {
                None => (outcome.counts.differences(), "All", p.text),
                Some(s) => (outcome.counts.get(s), status_label(s), status_color(p, s)),
            };
            if chip(ui, &count(n), label, color, self.status == status).clicked() {
                self.status = status;
                self.limit = FIRST_RECORDS;
            }
        }
    }
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(bold_font(14.0)));
}

fn status_label(status: RecordStatus) -> &'static str {
    match status {
        RecordStatus::Changed => "Changed",
        RecordStatus::Added => "Added",
        RecordStatus::Removed => "Removed",
    }
}

fn status_color(p: &Palette, status: RecordStatus) -> Color32 {
    match status {
        RecordStatus::Changed => p.modified,
        RecordStatus::Added => p.add,
        RecordStatus::Removed => p.rem,
    }
}

fn show_tiles(ui: &mut Ui, outcome: &Outcome) {
    let p = palette(ui);
    let counts = &outcome.counts;
    let file = |side: Side| {
        let file = &outcome.files[side];
        format!("{}, {}", file.format.name(), bytes(file.bytes))
    };
    let matched = if outcome.key.is_empty() {
        "matched by position".to_string()
    } else {
        format!("matched by {}", outcome.key)
    };
    let time = format!("compared in {:.1} s", outcome.elapsed.as_secs_f64());
    let records = |side: Side| outcome.files[side].records;
    let tiles = [
        (
            records(Side::Left),
            "Original records",
            file(Side::Left),
            p.text,
        ),
        (
            records(Side::Right),
            "Modified records",
            file(Side::Right),
            p.text,
        ),
        (counts.same, "Unchanged", time, p.text),
        (counts.changed, "Changed", matched, p.modified),
        (counts.added, "Added", String::new(), p.add),
        (counts.removed, "Removed", String::new(), p.rem),
    ];
    let per_row = if ui.available_width() < 860.0 { 3 } else { 6 };
    for row in tiles.chunks(per_row) {
        ui.columns(per_row, |columns| {
            for (ui, (n, label, note, color)) in columns.iter_mut().zip(row) {
                card(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.set_width(ui.available_width());
                    let number = RichText::new(count(*n)).font(bold_font(20.0));
                    ui.label(number.color(*color));
                    ui.label(RichText::new(*label).size(SMALL_SIZE).color(p.muted));
                    let note = RichText::new(note).size(11.0).color(p.faint);
                    ui.add(eframe::egui::Label::new(note).truncate());
                });
            }
        });
    }
}

/// "1 record is", "2 records are".
fn records(n: u64, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 record {one}"),
        n => format!("{} records {many}", count(n)),
    }
}

fn warnings(outcome: &Outcome) -> Vec<String> {
    let mut warnings = Vec::new();
    for side in Side::BOTH {
        let file: &FileSummary = &outcome.files[side];
        let mut warn = |text: String| warnings.push(format!("{}: {text}", side.name()));
        if let Some(problem) = &file.problem {
            warn(format!("{problem}."));
        }
        if file.duplicates > 0 {
            warn(format!(
                "{} a key with an earlier record. Duplicates are paired in file order.",
                records(file.duplicates, "shares", "share")
            ));
        }
        if file.no_key > 0 {
            warn(format!(
                "{} no “{}” field and counts as added or removed.",
                records(file.no_key, "has", "have"),
                outcome.key
            ));
        }
        if file.invalid > 0 {
            warn(format!(
                "{} not valid JSON and skipped. First: {}",
                records(file.invalid, "is", "are"),
                file.first_error.as_deref().unwrap_or("")
            ));
        }
    }
    if !outcome.pattern_errors.is_empty() {
        let errors = outcome.pattern_errors.join("; ");
        warnings.push(format!("Not understood: {errors}"));
    }
    warnings
}

fn show_fields(ui: &mut Ui, fields: &[FieldCount]) {
    if fields.is_empty() {
        small_note(ui, "No field-level differences.");
        return;
    }
    let most = fields[0].count.max(1);
    let list = ScrollArea::vertical()
        .id_salt("fields")
        .max_height(LIST_HEIGHT);
    list.show(ui, |ui| {
        for field in fields.iter().take(MOST_FIELDS) {
            show_field(ui, field, most);
        }
        if fields.len() > MOST_FIELDS {
            let text = format!(
                "These are the {} fields that differ most often. The full report has all of them.",
                count(MOST_FIELDS)
            );
            small_note(ui, &text);
        }
    });
}

fn show_field(ui: &mut Ui, field: &FieldCount, most: u64) {
    let p = palette(ui);
    let size = vec2(ui.available_width(), 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let (line, below) = rect.split_top_bottom_at_y(rect.top() + 22.0);
    let verb = kind_label(field.kind).to_lowercase();
    let note = format!("{verb} in {}", count(field.count));
    let painter = ui.painter();
    let note = painter.layout_no_wrap(note, ui_font(SMALL_SIZE), p.muted);
    let left = line.right() - note.size().x;
    let at = eframe::egui::pos2(left, line.center().y - note.size().y / 2.0);
    painter.galley(at, note, p.muted);
    let path = path_label(&field.path);
    let room = line.with_max_x(left - 10.0);
    paint_path(painter, room, path, code_font(SMALL_SIZE), p.text);

    let meter = Rect::from_min_size(below.min, vec2(rect.width(), 4.0));
    painter.rect_filled(meter, 2, p.raised);
    let share = (field.count as f32 / most as f32).max(0.02);
    let filled = meter.with_max_x(meter.left() + meter.width() * share);
    painter.rect_filled(filled, 2, p.kind(field.kind));
    response.on_hover_text_at_pointer(path);
}

/// Returns what a click asks for.
fn show_sample(ui: &mut Ui, index: usize, sample: &Sample) -> Option<LargeAction> {
    let p = palette(ui);
    let height = if sample.changes.is_empty() {
        28.0
    } else {
        46.0
    };
    let size = vec2(ui.available_width(), height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().rect_filled(rect, 6, p.hover);
    }
    let edge = rect.with_max_x(rect.left() + 3.0).shrink2(vec2(0.0, 4.0));
    ui.painter()
        .rect_filled(edge, 1, status_color(p, sample.status));

    let (text, buttons) = rect.split_left_right_at_x(rect.right() - 108.0);
    let inside = text.shrink2(vec2(12.0, 5.0));
    let top = inside.with_max_y(inside.top() + 18.0);
    let status = format!("{}, {}", status_label(sample.status), places(sample));
    let mut job = simple(&sample.key, bold_font(SMALL_SIZE), p.text);
    let quiet = TextFormat::simple(ui_font(11.0), p.muted);
    job.append(&status, 14.0, quiet);
    paint_line(ui.painter(), top, job);
    if !sample.changes.is_empty() {
        let below = inside.with_min_y(top.bottom());
        paint_line(ui.painter(), below, changes_line(p, sample));
    }
    let is_clicked = response
        .on_hover_text("Show this record in the files")
        .clicked();
    let compare = ui.place(buttons, |ui: &mut Ui| mini_button(ui, "Compare fields"));
    let compare = compare.on_hover_text("Open only this record side by side");
    if compare.clicked() {
        return Some(LargeAction::OpenSample(index));
    }
    is_clicked.then_some(LargeAction::ViewSample(index))
}

/// Which records of the files they are.
fn places(sample: &Sample) -> String {
    let number = |side: Side| sample.records[side].map(|at| count(at.ordinal));
    match (number(Side::Left), number(Side::Right)) {
        (Some(left), Some(right)) => format!("records {left} / {right}"),
        (left, right) => format!("record {}", left.or(right).unwrap_or_default()),
    }
}

fn changes_line(p: &Palette, sample: &Sample) -> LayoutJob {
    const MOST: usize = 3;
    let font = code_font(TINY_SIZE);
    let mut job = LayoutJob::default();
    let mut add = |text: &str, color: Color32| {
        append_text(&mut job, text, &TextFormat::simple(font.clone(), color));
    };
    for (index, change) in sample.changes.iter().take(MOST).enumerate() {
        if index > 0 {
            add("; ", p.muted);
        }
        add_change(p, change, &mut add);
    }
    if sample.change_count > MOST {
        let more = format!("; +{} more", sample.change_count - MOST);
        add(&more, p.muted);
    }
    job
}

fn add_change(p: &Palette, change: &SampleChange, add: &mut impl FnMut(&str, Color32)) {
    let path = match change.path.as_str() {
        "" => "(value)",
        path => path,
    };
    let old = change.old.as_deref().unwrap_or("");
    let new = change.new.as_deref().unwrap_or("");
    add(&format!("{path}: "), p.muted);
    match change.kind {
        ChangeKind::Modified => {
            add(old, p.rem);
            add(" → ", p.muted);
            add(new, p.add);
            if let Some(delta) = &change.delta {
                add(&format!(" ({delta})"), p.muted);
            }
        }
        ChangeKind::Added => {
            add("added ", p.muted);
            add(new, p.add);
        }
        kind => add(&kind_label(kind).to_lowercase(), p.muted),
    }
}
