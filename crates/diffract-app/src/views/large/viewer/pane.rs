//! One file in the viewer: what is on screen, where to go, what is selected.

use std::ops::Range;
use std::path::Path;
use std::time::{Duration, Instant};

use diffract_bigfile::{BigFile, Extent, Hit, Query, Row, Search};
use eframe::egui::{Context, Rect};

use crate::code::{count_chars, Selection};
use crate::format::bytes;
use crate::widgets::Scroll;

pub(super) const ROW: f32 = 20.0;

/// Most text that is copied at once.
const MOST_COPIED: usize = 64 << 20;

/// More bytes than the rows on a screen usually have.
const SCREENFUL: u64 = 1 << 20;

const CHECK_FOR_CHANGES: Duration = Duration::from_secs(1);

pub(super) struct FilePane {
    pub file: BigFile,
    pub scroll: Scroll,
    /// Lines are rows of the file here.
    pub selection: Selection,
    /// The part of the file to point out.
    pub marked: Option<Range<u64>>,
    pub found: Option<Finding>,
    /// Most characters in a row so far.
    pub widest: usize,
    /// The file could not be read any more.
    pub problem: Option<String>,
    target: Option<Target>,
    rows: LoadedRows,
    checked: Instant,
    pub has_changed: bool,
}

/// Where to go once that part of the file is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// Counted from 0.
    Line(u64),
    Byte(u64),
    /// The row with this byte goes to the top.
    Top(u64),
}

/// Rows on screen.
#[derive(Default)]
struct LoadedRows {
    range: Range<u64>,
    rows: Vec<Row>,
}

/// A search and the hit that was gone to last.
pub(super) struct Finding {
    pub search: Search,
    pub query: Query,
    pub current: Option<usize>,
    /// Go to the first hit from here on when there is one.
    first_from: Option<u64>,
    pub list: super::hits::HitList,
}

impl FilePane {
    pub fn open(ctx: &Context, path: &Path) -> Result<FilePane, String> {
        let ctx = ctx.clone();
        let file = BigFile::open(path, move || ctx.request_repaint())
            .map_err(|error| format!("Couldn't open {}: {error}", path.display()))?;
        Ok(FilePane {
            file,
            scroll: Scroll::default(),
            selection: Selection::default(),
            marked: None,
            found: None,
            widest: 0,
            problem: None,
            target: None,
            rows: LoadedRows::default(),
            checked: Instant::now(),
            has_changed: false,
        })
    }

    /// The file as it is now, at the place shown here.
    pub fn reopen(&self, ctx: &Context) -> Result<FilePane, String> {
        let mut pane = FilePane::open(ctx, self.file.path())?;
        pane.target = self.rows.rows.first().map(|row| Target::Top(row.offset));
        pane.scroll.x = self.scroll.x;
        pane.widest = self.widest;
        Ok(pane)
    }

    pub fn is_busy(&self) -> bool {
        let extent = self.file.extent();
        let is_reading = !extent.is_complete && extent.error.is_none();
        let is_searching = self.found.as_ref().is_some_and(|f| !f.search.is_done());
        is_reading || is_searching
    }

    pub fn go_to_line(&mut self, line: u64) {
        self.target = Some(Target::Line(line));
    }

    /// Go to a part of the file and point it out.
    pub fn mark(&mut self, part: Range<u64>) {
        self.target = Some(Target::Byte(part.start));
        self.marked = Some(part);
    }

    pub fn search(&mut self, ctx: &Context, query: Query) {
        let ctx = ctx.clone();
        let done = move || ctx.request_repaint();
        let first_from = Some(self.rows.rows.first().map_or(0, |row| row.offset));
        match Search::start(self.file.path(), query.clone(), done) {
            Ok(search) => {
                self.found = Some(Finding {
                    search,
                    query,
                    current: None,
                    first_from,
                    list: Default::default(),
                });
            }
            Err(error) => self.problem = Some(error.to_string()),
        }
    }

    pub fn select_hit(&mut self, index: usize) {
        let Some(found) = &mut self.found else {
            return;
        };
        if let Some(hit) = found.search.hit(index) {
            found.first_from = None;
            found.current = Some(index);
            found.list.reveal(index);
            self.target = Some(Target::Byte(hit.offset));
        }
    }

    /// Go to the next hit, or the one before, and around at the ends.
    pub fn step(&mut self, forward: bool) {
        let Some(found) = &self.found else {
            return;
        };
        let kept = found.search.kept();
        if kept == 0 {
            return;
        }
        self.select_hit(match (found.current, forward) {
            (None, true) => 0,
            (None, false) => kept - 1,
            (Some(at), true) => (at + 1) % kept,
            (Some(at), false) => (at + kept - 1) % kept,
        });
    }

    /// Take in what happened in the background.
    pub fn update(&mut self) {
        if self.checked.elapsed() > CHECK_FOR_CHANGES {
            self.checked = Instant::now();
            self.has_changed = self.file.has_changed();
        }
        let Some(found) = &self.found else {
            return;
        };
        let Some(from) = found.first_from else {
            return;
        };
        let first = found.search.first_from(from);
        // From the start again when there is none further down.
        let is_over = found.search.is_done() && found.search.kept() > 0;
        if let Some(hit) = first.or(is_over.then_some(0)) {
            self.select_hit(hit);
        }
    }

    pub fn current_hit(&self) -> Option<Hit> {
        let found = self.found.as_ref()?;
        found.search.hit(found.current?)
    }

    /// Scroll to where the pane should go, if that part is known already.
    pub fn follow_target(&mut self, view: Rect, char_width: f32, extent: &Extent) {
        let Some(target) = self.target else {
            return;
        };
        let is_known = match target {
            Target::Line(line) => line < extent.lines,
            Target::Byte(byte) => byte < extent.bytes_read,
            // With the rows below it, or it could not be at the top yet.
            Target::Top(byte) => byte + SCREENFUL < extent.bytes_read,
        };
        if !is_known && !extent.is_complete && extent.error.is_none() {
            return;
        }
        self.target = None;
        if let Err(error) = self.go_to(target, view, char_width) {
            self.problem = Some(error.to_string());
        }
    }

    fn go_to(&mut self, target: Target, view: Rect, char_width: f32) -> std::io::Result<()> {
        let row = match target {
            Target::Line(line) => self.file.row_of_line(line)?,
            Target::Byte(byte) => self.file.row_at(byte)?,
            Target::Top(byte) => {
                let row = self.file.row_at(byte)?;
                self.scroll.y = row as f64 * f64::from(ROW);
                return Ok(());
            }
        };
        let first = self.scroll.rows(view, ROW, usize::MAX);
        // Rows near the edges have too little around them.
        let is_in_view = (first.start + 2..first.end.saturating_sub(3)).contains(&(row as usize));
        if !is_in_view {
            self.scroll.reveal_row(view.height(), ROW, row as usize);
        }
        let Some(shown) = self.file.rows(row..row + 1)?.pop() else {
            return Ok(());
        };
        let column = match target {
            Target::Line(_) | Target::Top(_) => 0,
            Target::Byte(byte) => {
                let inside = floor_char(&shown.text, (byte - shown.offset.min(byte)) as usize);
                count_chars(&shown.text[..inside])
            }
        };
        self.widest = self.widest.max(count_chars(&shown.text));
        let x = column as f64 * f64::from(char_width);
        let width = f64::from(view.width());
        if x < self.scroll.x || x > self.scroll.x + width * 0.8 {
            self.scroll.x = if x < width * 0.8 {
                0.0
            } else {
                x - width / 3.0
            };
        }
        Ok(())
    }

    /// Have the given rows in memory.
    pub fn load(&mut self, range: Range<u64>) {
        if self.rows.range == range {
            return;
        }
        match self.file.rows(range.clone()) {
            Ok(rows) => {
                let widest = rows.iter().map(|row| count_chars(&row.text)).max();
                self.widest = self.widest.max(widest.unwrap_or(0));
                self.rows = LoadedRows { range, rows };
            }
            Err(error) => self.problem = Some(error.to_string()),
        }
    }

    /// The loaded rows with their numbers.
    pub fn loaded(&self) -> impl Iterator<Item = (usize, &Row)> {
        (self.rows.range.start as usize..).zip(&self.rows.rows)
    }

    pub fn loaded_row(&self, index: usize) -> Option<&Row> {
        let inside = index.checked_sub(self.rows.range.start as usize)?;
        self.rows.rows.get(inside)
    }

    /// The selected text, read from the file. `None` when nothing is
    /// selected.
    pub fn selected_text(&self) -> Option<Result<String, String>> {
        if self.selection.is_empty() {
            return None;
        }
        let lines = self.selection.lines(usize::MAX);
        let mut index = lines.start;
        let mut text = String::new();
        let range = lines.start as u64..lines.end as u64;
        let read = self.file.for_each_row(range, |row| {
            if let Some(part) = self.selection.part_of(index, row.text.len()) {
                text.push_str(row.text.get(part.bytes).unwrap_or_default());
                if part.has_break && !row.is_cut {
                    text.push('\n');
                }
            }
            index += 1;
            text.len() <= MOST_COPIED
        });
        if let Err(error) = read {
            return Some(Err(error.to_string()));
        }
        Some(if text.len() > MOST_COPIED {
            let most = bytes(MOST_COPIED as u64);
            Err(format!("Up to {most} can be copied at once"))
        } else {
            Ok(text)
        })
    }
}

/// The start of the character a byte belongs to.
pub(super) fn floor_char(text: &str, byte: usize) -> usize {
    let mut at = byte.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}
