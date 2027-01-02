//! Turning one line of JSON into coloured text.

use std::ops::Range;

use eframe::egui::{text::LayoutJob, Color32, FontId, Stroke, TextFormat};

use super::bidi::{push, segments, Segment};
use super::invisible::{special, Special};
use super::tokens::{tokenize, TokenKind};
use crate::theme::Palette;

/// Longest part of a line that is drawn.
pub const MAX_CHARS: usize = 4000;

/// How to draw a line.
pub struct LineLook<'l> {
    pub palette: &'l Palette,
    pub font: FontId,
    /// Bytes that differ from the other side, and their background.
    pub emphasis: Option<(Range<usize>, Color32)>,
    /// Lower-case text to underline.
    pub needle: &'l str,
    pub opacity: f32,
}

/// What applies to a run of characters.
#[derive(Clone, Copy, Default, PartialEq)]
struct Style {
    token: Option<TokenKind>,
    is_emphasized: bool,
    is_hit: bool,
    special: Option<Special>,
}

impl LineLook<'_> {
    /// Invisible characters are replaced by marks, so the result is only for
    /// showing, not for finding positions in the text.
    pub fn job(&self, line: &str) -> LayoutJob {
        self.job_in_order(line).0
    }

    /// Also returns which part of the line each section shows.
    pub(super) fn job_in_order(&self, line: &str) -> (LayoutJob, Vec<Segment>) {
        let end = line.char_indices().nth(MAX_CHARS).map(|(at, _)| at);
        let shown = &line[..end.unwrap_or(line.len())];
        let styles = self.styles(shown);
        let mut job = LayoutJob::default();
        let segments = segments(shown, |a, b| styles[a] == styles[b]);
        for segment in &segments {
            self.append(&mut job, &segment.text(shown), styles[segment.bytes.start]);
        }
        if let Some(end) = end {
            let more = crate::format::count(line[end..].chars().count());
            let format = self.format(self.palette.token_punctuation);
            push(&mut job, &format!("  … {more} more characters"), format);
        }
        (job, segments)
    }

    /// One style per byte; all bytes of a character get the same.
    fn styles(&self, line: &str) -> Vec<Style> {
        let mut styles = vec![Style::default(); line.len()];
        for (range, kind) in tokenize(line) {
            for style in &mut styles[range] {
                style.token = Some(kind);
            }
        }
        if let Some((range, _)) = &self.emphasis {
            let end = range.end.min(line.len());
            for style in &mut styles[range.start.min(end)..end] {
                style.is_emphasized = true;
            }
        }
        for range in find_all(line, self.needle) {
            for style in &mut styles[range] {
                style.is_hit = true;
            }
        }
        if !line.is_ascii() {
            let mut before = 0;
            for (at, c) in line.char_indices() {
                if let Some(found) = special(c) {
                    let is_accent = found == Special::Combining;
                    let from = if is_accent { before } else { at };
                    for style in &mut styles[from..at + c.len_utf8()] {
                        style.special = Some(found);
                    }
                }
                before = at;
            }
        }
        styles
    }

    fn append(&self, job: &mut LayoutJob, text: &str, style: Style) {
        let p = self.palette;
        let mut format = self.format(match style.token {
            None => p.text,
            Some(kind) => token_color(p, kind),
        });
        if let Some((_, color)) = self.emphasis.as_ref().filter(|_| style.is_emphasized) {
            format.background = *color;
        }
        if style.is_hit {
            format.underline = Stroke::new(2.0, p.accent);
        }
        let marks = |mark: &str| mark.repeat(text.chars().count());
        match style.special {
            None => push(job, text, format),
            Some(Special::Combining) => {
                format.underline = Stroke::new(1.0, p.accent);
                push(job, text, format);
            }
            Some(Special::Space) => {
                format.color = p.accent;
                format.background = p.mark(p.accent);
                push(job, &marks("·"), format);
            }
            Some(Special::ZeroWidth) => {
                format.color = p.rem;
                push(job, &marks("|"), format);
            }
        }
    }

    fn format(&self, color: Color32) -> TextFormat {
        TextFormat::simple(self.font.clone(), color.gamma_multiply(self.opacity))
    }
}

/// Text with syntax colours only, character for character. Also returns which
/// part of the line each section shows.
pub fn plain_line(line: &str, palette: &Palette, font: FontId) -> (LayoutJob, Vec<Segment>) {
    let format = |color| TextFormat::simple(font.clone(), color);
    let tokens = tokenize(line);
    let token_at = |at: usize| {
        let after = tokens.partition_point(|(range, _)| range.end <= at);
        tokens.get(after).filter(|(range, _)| range.start <= at)
    };
    let kind_at = |at: usize| token_at(at).map(|(_, kind)| *kind);
    let segments = segments(line, |a, b| kind_at(a) == kind_at(b));
    let mut job = LayoutJob::default();
    for segment in &segments {
        let kind = kind_at(segment.bytes.start);
        let color = kind.map_or(palette.text, |kind| token_color(palette, kind));
        push(&mut job, &segment.text(line), format(color));
    }
    if line.is_empty() {
        job.append("", 0.0, format(palette.text));
    }
    (job, segments)
}

fn token_color(p: &Palette, kind: TokenKind) -> Color32 {
    match kind {
        TokenKind::Key => p.token_key,
        TokenKind::String => p.token_string,
        TokenKind::Number => p.token_number,
        TokenKind::Literal => p.token_literal,
        TokenKind::Punctuation => p.token_punctuation,
    }
}

/// Where a lower-case text appears in a line, ignoring case.
fn find_all(line: &str, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    let lower = line.to_lowercase();
    // A few letters change length in lower case; then positions don't fit.
    if lower.len() != line.len() {
        return Vec::new();
    }
    let found = lower.match_indices(needle);
    found
        .map(|(at, hit)| at..at + hit.len())
        .filter(|range| line.is_char_boundary(range.start) && line.is_char_boundary(range.end))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Theme;

    fn look(emphasis: Option<Range<usize>>, needle: &'static str) -> LineLook<'static> {
        LineLook {
            palette: Palette::of_theme(Theme::Dark),
            font: FontId::monospace(12.0),
            emphasis: emphasis.map(|range| (range, Color32::RED)),
            needle,
            opacity: 1.0,
        }
    }

    #[test]
    fn marks_what_differs_and_what_matches() {
        let line = r#"  "name": "Ann","#;
        let job = look(Some(11..14), "nam").job(line);
        assert_eq!(job.text, line);
        let part = |pick: fn(&TextFormat) -> bool| -> String {
            let sections = job.sections.iter().filter(|s| pick(&s.format));
            let texts = sections.map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0]);
            texts.collect()
        };
        assert_eq!(part(|f| f.background == Color32::RED), "Ann");
        assert_eq!(part(|f| f.underline.width > 0.0), "nam");
    }

    #[test]
    fn shows_invisible_characters_and_cuts_long_lines() {
        assert_eq!(look(None, "").job("a\u{a0}b\u{200b}").text, "a·b|");
        let long = "é".repeat(MAX_CHARS + 1200);
        let text = look(None, "").job(&long).text;
        assert!(text.ends_with("é  … 1,200 more characters"));
    }

    #[test]
    fn coloured_text_is_unchanged() {
        for line in ["", "  ", r#"{"a": nope, "b":1} // x"#] {
            let palette = Palette::of_theme(Theme::Light);
            assert_eq!(
                plain_line(line, palette, FontId::monospace(12.0)).0.text,
                line
            );
        }
    }
}
