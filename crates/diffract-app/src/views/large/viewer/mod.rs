//! Reading large files: one file, or both side by side.

mod bar;
mod hits;
mod paint;
mod pane;

use std::path::PathBuf;
use std::time::Duration;

use diffract_core::huge::{Outcome, Sample};
use diffract_core::{Side, Sides};
use eframe::egui::{
    pos2, vec2, Align2, Context, Frame, Key, Margin, Modifiers, Rect, Sense, Stroke, Ui,
};

use bar::{Bar, BarState, Request};
use hits::LIST_HEIGHT;
use pane::FilePane;

use crate::app::{Action, LargeAction};
use crate::format::{bytes, count};
use crate::theme::{bold_font, palette, ui_font, SMALL_SIZE, UI_SIZE};
use crate::widgets::{mini_button, side_color};

const HEAD: f32 = 34.0;

pub struct Viewer {
    panes: Sides<Option<FilePane>>,
    /// Where the controls apply.
    active: Side,
    bar: Bar,
    /// The listed record that is pointed out: its place in the list and key.
    record: Option<(usize, String)>,
}

impl Default for Viewer {
    fn default() -> Viewer {
        Viewer {
            panes: Sides::default(),
            active: Side::Left,
            bar: Bar::default(),
            record: None,
        }
    }
}

impl Viewer {
    /// Show these files. Those that are open already stay as they are.
    pub fn open(
        &mut self,
        ctx: &Context,
        paths: Sides<Option<PathBuf>>,
        active: Side,
    ) -> Result<(), String> {
        let mut problems = Vec::new();
        self.record = None;
        self.active = active;
        for side in Side::BOTH {
            let Some(path) = &paths[side] else {
                self.panes[side] = None;
                continue;
            };
            let is_open = |pane: &FilePane| pane.file.path() == path && !pane.file.has_changed();
            if !self.panes[side].as_ref().is_some_and(is_open) {
                self.bar.reset();
                self.panes[side] = match FilePane::open(ctx, path) {
                    Ok(pane) => Some(pane),
                    Err(problem) => {
                        problems.push(problem);
                        None
                    }
                };
            }
            if let Some(pane) = &mut self.panes[side] {
                pane.marked = None;
            }
        }
        if self.panes[active].is_none() {
            self.active = active.other();
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems.join("\n"))
        }
    }

    pub fn is_empty(&self) -> bool {
        Side::BOTH.iter().all(|side| self.panes[*side].is_none())
    }

    /// Point out a record that a comparison found.
    pub fn show_record(&mut self, index: usize, sample: &Sample) {
        self.record = Some((index, sample.key.clone()));
        for side in Side::BOTH {
            if let (Some(pane), Some(at)) = (&mut self.panes[side], sample.records[side]) {
                pane.mark(at.offset..at.offset + u64::from(at.len));
            }
        }
    }

    pub fn focus_search(&mut self) {
        self.bar.focus();
    }

    pub fn is_busy(&self) -> bool {
        Side::BOTH
            .iter()
            .filter_map(|side| self.panes[*side].as_ref())
            .any(FilePane::is_busy)
    }

    pub fn show(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        for side in Side::BOTH {
            if let Some(pane) = &mut self.panes[side] {
                pane.update();
            }
        }
        if self.is_busy() {
            // For the progress; the end of the work repaints by itself.
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        let request = self.show_bar(ui).or_else(|| step_key(ui));
        if let Some(request) = request {
            self.carry_out(ui.ctx(), request, actions);
        }

        let area = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(area);
        let middle = area.center().x;
        match (self.panes.left.is_some(), self.panes.right.is_some()) {
            (true, true) => {
                let gap = Stroke::new(1.0, palette(ui).line);
                let (left, right) = area.split_left_right_at_x(middle);
                self.show_pane(ui, Side::Left, left.with_max_x(middle - 1.0), actions);
                self.show_pane(ui, Side::Right, right, actions);
                ui.painter().vline(middle - 0.5, area.y_range(), gap);
            }
            (true, false) => self.show_pane(ui, Side::Left, area, actions),
            (false, true) => self.show_pane(ui, Side::Right, area, actions),
            (false, false) => {}
        }
    }

    fn show_bar(&mut self, ui: &mut Ui) -> Option<Request> {
        let found = Side::BOTH
            .iter()
            .filter_map(|side| self.panes[*side].as_ref()?.found.as_ref());
        let state = BarState {
            is_searching: found.clone().any(|found| !found.search.is_done()),
            has_hits: found.clone().any(|found| found.search.kept() > 0),
            record: self.record.as_ref().map(|(_, key)| key.as_str()),
        };
        let bar = &mut self.bar;
        let frame = Frame::new()
            .fill(palette(ui).surface)
            .inner_margin(Margin::symmetric(12, 8));
        let shown = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            bar.show(ui, &state)
        });
        shown.inner
    }

    fn carry_out(&mut self, ctx: &Context, request: Request, actions: &mut Vec<Action>) {
        match request {
            Request::Close => actions.push(Action::Large(LargeAction::CloseViewer)),
            Request::CompareRecord => {
                if let Some((index, _)) = self.record {
                    actions.push(Action::Large(LargeAction::OpenSample(index)));
                }
            }
            Request::Search(query) => {
                for side in Side::BOTH {
                    if let Some(pane) = &mut self.panes[side] {
                        pane.search(ctx, query.clone());
                    }
                }
            }
            Request::StopSearch => {
                for side in Side::BOTH {
                    let pane = self.panes[side].as_ref();
                    if let Some(found) = pane.and_then(|pane| pane.found.as_ref()) {
                        found.search.stop();
                    }
                }
            }
            Request::Step { forward } => {
                let has_hits = |side: &Side| {
                    let found = self.panes[*side].as_ref().and_then(|p| p.found.as_ref());
                    found.is_some_and(|found| found.search.kept() > 0)
                };
                let sides = [self.active, self.active.other()];
                if let Some(side) = sides.into_iter().find(has_hits) {
                    self.active = side;
                    if let Some(pane) = &mut self.panes[side] {
                        pane.step(forward);
                    }
                }
            }
            Request::GoToLine(line) => {
                if let Some(pane) = &mut self.panes[self.active] {
                    pane.go_to_line(line.saturating_sub(1));
                }
            }
        }
    }

    fn show_pane(&mut self, ui: &mut Ui, side: Side, area: Rect, actions: &mut Vec<Action>) {
        let is_pair = self.panes[side.other()].is_some();
        let is_active = is_pair && self.active == side;
        let Some(pane) = &mut self.panes[side] else {
            return;
        };
        let (head, mut body) = area.split_top_bottom_at_y(area.top() + HEAD);
        if show_heading(ui, head, side, pane, is_active) {
            match pane.reopen(ui.ctx()) {
                Ok(new) => *pane = new,
                Err(problem) => actions.push(Action::Tell(problem)),
            }
            self.bar.reset();
        }

        let id = ui.scope_id().with(("large file", side));
        let mut clicked = None;
        if let Some(found) = pane.found.as_mut().filter(|f| f.search.kept() > 0) {
            let height = LIST_HEIGHT.min(body.height() / 2.0);
            let (text, list) = body.split_top_bottom_at_y(body.bottom() - height);
            body = text;
            let source = (&pane.file, &found.search);
            clicked = found
                .list
                .show(ui, id.with("hits"), list, source, found.current);
        }
        if let Some(hit) = clicked {
            pane.select_hit(hit);
        }
        let name = format!("{} file", side.name());
        if pane.show_text(ui, id, body, &name, actions) || clicked.is_some() {
            self.active = side;
        }
    }
}

/// The files a comparison was made of.
pub(super) fn compared_files(outcome: &Outcome) -> Sides<Option<PathBuf>> {
    Sides::from_fn(|side| Some(outcome.files[side].path.clone()))
}

fn step_key(ui: &Ui) -> Option<Request> {
    let pressed = |modifiers| ui.input_mut(|i| i.consume_key(modifiers, Key::F3));
    if pressed(Modifiers::SHIFT) {
        return Some(Request::Step { forward: false });
    }
    pressed(Modifiers::NONE).then_some(Request::Step { forward: true })
}

/// Returns whether to load the file again.
fn show_heading(ui: &mut Ui, rect: Rect, side: Side, pane: &FilePane, is_active: bool) -> bool {
    let p = palette(ui);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, p.surface);
    let edge = if is_active { p.accent } else { p.line_soft };
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, edge));
    let mut at = rect.left_center() + vec2(12.0, 0.0);
    let mut write = |text: &str, font, color, gap: f32| {
        let end = painter.text(at, Align2::LEFT_CENTER, text, font, color);
        at.x = end.right() + gap;
    };
    write("■", ui_font(11.0), side_color(p, side), 7.0);
    let name = pane.file.path().file_name().unwrap_or_default();
    write(&name.to_string_lossy(), bold_font(UI_SIZE), p.text, 10.0);
    write(&reading_state(pane), ui_font(SMALL_SIZE), p.muted, 14.0);
    if let Some(text) = search_state(pane) {
        write(&text, ui_font(SMALL_SIZE), p.modified, 14.0);
    }
    let whole = Rect::from_min_max(rect.min, pos2(rect.right() - 80.0, rect.bottom()));
    ui.interact(whole, ui.scope_id().with(("path", side)), Sense::hover())
        .on_hover_text(pane.file.path().display().to_string());

    let extent = pane.file.extent();
    let problem = pane.problem.clone().or(extent.error);
    let note = match &problem {
        Some(problem) => problem.as_str(),
        None if pane.has_changed => "The file changed on disk",
        None => return false,
    };
    let place = Rect::from_min_max(pos2(rect.right() - 76.0, rect.top()), rect.max);
    let reload = ui.place(place, |ui: &mut Ui| mini_button(ui, "Reload"));
    reload.on_hover_text(note).clicked()
}

fn reading_state(pane: &FilePane) -> String {
    let extent = pane.file.extent();
    let size = pane.file.size();
    if extent.is_complete {
        let lines = if extent.lines == 1 { "line" } else { "lines" };
        return format!("{}, {} {lines}", bytes(size), count(extent.lines));
    }
    format!(
        "{}, reading {}",
        bytes(size),
        percent(extent.bytes_read, size)
    )
}

fn search_state(pane: &FilePane) -> Option<String> {
    let found = pane.found.as_ref()?;
    let search = &found.search;
    if let Some(error) = search.error() {
        return Some(error);
    }
    let total = search.total();
    let hits = match (found.current, total) {
        (_, 0) => "no matches".to_string(),
        (Some(current), _) => format!("{} of {} matches", count(current + 1), count(total)),
        (None, 1) => "1 match".to_string(),
        (None, _) => format!("{} matches", count(total)),
    };
    if !search.is_done() {
        let share = percent(search.bytes_read(), pane.file.size());
        return Some(format!("{hits}, searching {share}"));
    }
    if search.is_stopped() {
        return Some(format!("{hits}, stopped"));
    }
    Some(hits)
}

fn percent(part: u64, whole: u64) -> String {
    format!("{} %", part * 100 / whole.max(1))
}

#[cfg(test)]
impl Viewer {
    pub fn fill_search(&mut self, text: &str) {
        self.bar.fill(text);
    }

    pub fn go_to_line(&mut self, line: u64) {
        let pane = self.panes[self.active].as_mut().unwrap();
        pane.go_to_line(line - 1);
    }

    /// The number of hits in a file, and the line of the current one.
    pub fn found(&self, side: Side) -> (u64, Option<u64>) {
        let pane = self.panes[side].as_ref().unwrap();
        let total = pane.found.as_ref().map_or(0, |found| found.search.total());
        (total, pane.current_hit().map(|hit| hit.line + 1))
    }

    /// The numbers of the lines on screen.
    pub fn lines(&self, side: Side) -> Vec<u64> {
        let pane = self.panes[side].as_ref().unwrap();
        pane.loaded().map(|(_, row)| row.line + 1).collect()
    }
}
