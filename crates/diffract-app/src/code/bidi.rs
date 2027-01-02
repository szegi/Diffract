//! Text that runs from right to left. The toolkit lays everything out from
//! left to right and loses track of the characters in between, so a line is
//! handed to it in pieces that are in their order on screen already.

use std::ops::Range;

use eframe::egui::text::{ByteIndex, CCursor, CharIndex, LayoutJob, LayoutSection};
use eframe::egui::{Painter, Rangef, TextFormat, Vec2};
use unicode_bidi::{BidiInfo, Level};

use super::tokens::tokenize;
use super::{count_chars, nth_char};

/// A piece of a line with one look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub bytes: Range<usize>,
    pub is_rtl: bool,
}

pub fn has_rtl(text: &str) -> bool {
    !text.is_ascii() && text.chars().any(is_rtl)
}

fn is_rtl(c: char) -> bool {
    matches!(c,
        '\u{0590}'..='\u{08FF}'
        | '\u{FB1D}'..='\u{FDFF}'
        | '\u{FE70}'..='\u{FEFF}'
        | '\u{10800}'..='\u{10FFF}'
        | '\u{1E800}'..='\u{1EFFF}')
}

/// Cut a line into pieces, in their order on screen. `is_same` tells whether
/// the bytes at two places look the same.
pub fn segments(line: &str, is_same: impl Fn(usize, usize) -> bool) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut add = |bytes: Range<usize>, is_rtl: bool| {
        let first = segments.len();
        let mut start = bytes.start;
        for (at, c) in line[bytes.clone()].char_indices() {
            let at = bytes.start + at;
            let is_word_end = is_rtl && at > start && !is_one_word(&line[start..at], c);
            if at > start && (is_word_end || !is_same(start, at)) {
                segments.push(Segment {
                    bytes: start..at,
                    is_rtl,
                });
                start = at;
            }
        }
        if start < bytes.end {
            segments.push(Segment {
                bytes: start..bytes.end,
                is_rtl,
            });
        }
        if is_rtl {
            segments[first..].reverse();
        }
    };
    if !has_rtl(line) {
        add(0..line.len(), false);
        return segments;
    }
    for unit in units(line) {
        let text = &line[unit.clone()];
        let bidi = BidiInfo::new(text, Some(Level::ltr()));
        for paragraph in &bidi.paragraphs {
            let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
            for run in runs {
                let is_rtl = levels[run.start].is_rtl();
                add(unit.start + run.start..unit.start + run.end, is_rtl);
            }
        }
    }
    segments
}

/// Every value and name of the JSON on its own, so that two of them never
/// change places.
fn units(line: &str) -> Vec<Range<usize>> {
    let mut units = Vec::new();
    let mut end = 0;
    for (token, _) in tokenize(line) {
        if end < token.start {
            units.push(end..token.start);
        }
        end = token.end;
        units.push(token);
    }
    if end < line.len() {
        units.push(end..line.len());
    }
    units
}

/// Letters are joined only within a word. The toolkit would put words in the
/// wrong order.
fn is_one_word(word: &str, next: char) -> bool {
    let class = |c: char| match c {
        '\u{0590}'..='\u{05FF}' | '\u{FB1D}'..='\u{FB4F}' => 1,
        c if is_rtl(c) => 2,
        _ => 0,
    };
    let last = word.chars().next_back().map_or(0, class);
    last != 0 && last == class(next)
}

impl Segment {
    /// The text to hand over for it. It has as many characters.
    pub fn text(&self, line: &str) -> String {
        let text = &line[self.bytes.clone()];
        if !self.is_rtl {
            return text.to_string();
        }
        let mirror = |c| match c {
            '(' => ')',
            ')' => '(',
            '[' => ']',
            ']' => '[',
            '{' => '}',
            '}' => '{',
            '<' => '>',
            '>' => '<',
            c => c,
        };
        text.chars().map(mirror).collect()
    }
}

/// Add a piece of text. Other than `LayoutJob::append`, this keeps it apart
/// from a piece before it that looks the same: together they would be put in
/// another order.
pub fn push(job: &mut LayoutJob, text: &str, format: TextFormat) {
    let start = ByteIndex(job.text.len());
    job.text += text;
    let bytes = start..ByteIndex(job.text.len());
    job.sections.push(LayoutSection::new(bytes, format));
}

/// Add text of one look to a job.
pub fn append(job: &mut LayoutJob, text: &str, format: &TextFormat) {
    if !has_rtl(text) {
        job.append(text, 0.0, format.clone());
        return;
    }
    for segment in segments(text, |_, _| true) {
        push(job, &segment.text(text), format.clone());
    }
}

/// Where the characters of a line with text from right to left are.
pub struct Places(Vec<Placed>);

struct Placed {
    segment: Segment,
    x: Rangef,
    /// The left edge of every character and the right edge of the last, from
    /// the start of the segment. Only for text from left to right.
    edges: Vec<f32>,
}

impl Places {
    /// `job` has one section for each segment. `None` when everything runs
    /// from left to right.
    pub fn find(painter: &Painter, job: &LayoutJob, segments: Vec<Segment>) -> Option<Places> {
        if !segments.iter().any(|segment| segment.is_rtl) {
            return None;
        }
        let mut left = 0.0;
        let mut places = Vec::new();
        for (segment, section) in segments.into_iter().zip(&job.sections) {
            let text = &job.text[section.byte_range.start.0..section.byte_range.end.0];
            let mut alone = LayoutJob::default();
            alone.append(text, 0.0, section.format.clone());
            let galley = painter.layout_job(alone);
            let glyphs = galley.rows.iter().flat_map(|row| &row.glyphs);
            let width = glyphs
                .map(|glyph| glyph.pos.x + glyph.advance_width)
                .fold(0.0, f32::max);
            let edge = |index| {
                let cursor = CCursor::new(CharIndex(index));
                galley.pos_from_cursor(cursor).left()
            };
            let edges = match segment.is_rtl {
                true => Vec::new(),
                false => (0..=text.chars().count()).map(edge).collect(),
            };
            places.push(Placed {
                segment,
                x: Rangef::new(left, left + width),
                edges,
            });
            left += width;
        }
        Some(Places(places))
    }

    pub fn x_of(&self, line: &str, at: usize) -> f32 {
        // Between two directions there are two places. The one in the text
        // from left to right is where a caret is expected.
        let rank = |placed: &&Placed| {
            let bytes = &placed.segment.bytes;
            let is_edge = at == bytes.start || at == bytes.end;
            (placed.segment.is_rtl && is_edge, at == bytes.end)
        };
        let holds =
            |placed: &&Placed| placed.segment.bytes.start <= at && at <= placed.segment.bytes.end;
        let found = self.0.iter().filter(holds).min_by_key(rank);
        found.map_or(0.0, |placed| placed.x_of(line, at))
    }

    pub fn byte_at(&self, line: &str, x: f32) -> usize {
        let found = self.0.iter().find(|placed| x < placed.x.max);
        let Some(placed) = found.or(self.0.last()) else {
            return 0;
        };
        placed.byte_at(line, x)
    }

    /// What is covered by a part of the line. It can be in several places.
    pub fn spans(&self, line: &str, part: &Range<usize>) -> Vec<Rangef> {
        let mut spans: Vec<Rangef> = Vec::new();
        for placed in &self.0 {
            let bytes = &placed.segment.bytes;
            let (start, end) = (part.start.max(bytes.start), part.end.min(bytes.end));
            if start >= end {
                continue;
            }
            let (a, b) = (placed.x_of(line, start), placed.x_of(line, end));
            let span = Rangef::new(a.min(b), a.max(b));
            match spans.last_mut() {
                Some(last) if last.max >= span.min - 0.5 => last.max = span.max,
                _ => spans.push(span),
            }
        }
        spans
    }
}

impl Placed {
    fn x_of(&self, line: &str, at: usize) -> f32 {
        let index = count_chars(&line[self.segment.bytes.start..at]);
        if self.segment.is_rtl {
            // Letters in a word are about equally wide.
            let count = count_chars(&line[self.segment.bytes.clone()]);
            return self.x.max - self.x.span() * index as f32 / count as f32;
        }
        self.x.min + self.edges.get(index).copied().unwrap_or(self.x.span())
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        let text = &line[self.segment.bytes.clone()];
        let index = if self.segment.is_rtl {
            let share = (self.x.max - x) / self.x.span().max(1.0);
            (share.clamp(0.0, 1.0) * count_chars(text) as f32).round() as usize
        } else {
            let x = x - self.x.min;
            let after = self.edges.partition_point(|edge| *edge < x);
            let distance = |index: usize| (self.edges[index] - x).abs();
            match after {
                0 => 0,
                after if after == self.edges.len() => after - 1,
                after if distance(after - 1) <= distance(after) => after - 1,
                after => after,
            }
        };
        self.segment.bytes.start + nth_char(text, index)
    }
}

/// A position in a galley with text from left to right only.
pub fn x_in_galley(galley: &eframe::egui::Galley, index: usize) -> f32 {
    let cursor = CCursor::new(CharIndex(index));
    galley.pos_from_cursor(cursor).left()
}

pub fn index_in_galley(galley: &eframe::egui::Galley, x: f32) -> usize {
    galley.cursor_from_pos(Vec2::new(x, 0.0)).index.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(line: &str) -> Vec<String> {
        let segments = segments(line, |_, _| true);
        segments.iter().map(|s| s.text(line)).collect()
    }

    #[test]
    fn text_from_left_to_right_is_one_piece() {
        for line in ["", r#"{"a": "żółć 😀"}"#] {
            assert_eq!(shown(line).concat(), line);
            assert!(segments(line, |_, _| true).len() <= 1);
        }
    }

    #[test]
    fn words_are_in_their_order_on_screen() {
        // Latin letters and digits keep their direction.
        assert_eq!(
            shown(r#""a": "שלום עולם 100""#),
            [r#""a""#, ":", " ", "\"", "100", " ", "עולם", " ", "שלום", "\""]
        );
        assert_eq!(shown("\"مبلغ (א)\"").concat(), "\"(א) مبلغ\"");
        // Two values stay in their order.
        let two = shown(r#"["שלום","עולם"]"#).concat();
        assert_eq!(two, r#"["שלום","עולם"]"#);
    }

    #[test]
    fn every_position_is_found_again() {
        let line = r#"{"rtl":"שלום مرحبا 12","id":1}"#;
        let segments = segments(line, |_, _| true);
        let mut left = 0.0;
        let places = segments.into_iter().map(|segment| {
            let count = count_chars(&line[segment.bytes.clone()]);
            let width = count as f32 * 10.0;
            let x = Rangef::new(left, left + width);
            left += width;
            Placed {
                edges: (0..=count).map(|index| index as f32 * 10.0).collect(),
                segment,
                x,
            }
        });
        let places = Places(places.collect());
        let id = line.find("\"id\"").unwrap();
        for at in id..line.len() {
            let x = places.x_of(line, at);
            assert_eq!(places.byte_at(line, x + 1.0), at);
            assert_eq!(x, count_chars(&line[..at]) as f32 * 10.0);
        }
        // Inside a word, further means further left.
        let word = line.find('ש').unwrap();
        let x = |index: usize| places.x_of(line, word + index * 2);
        assert!(x(1) > x(2) && x(2) > x(3));
        assert_eq!(places.byte_at(line, x(2)), word + 4);
        assert_eq!(places.spans(line, &(0..line.len())).len(), 1);
        assert_eq!(places.spans(line, &(0..word + 4)).len(), 2);
    }
}
