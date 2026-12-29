//! Text with an index of its lines.

use std::ops::Range;

#[derive(Default)]
pub struct Buffer {
    text: String,
    /// Where each line after the first one starts.
    breaks: Vec<usize>,
    /// Characters in the longest line.
    widest: usize,
}

impl Buffer {
    pub fn new(text: String) -> Buffer {
        let mut buffer = Buffer {
            text,
            ..Buffer::default()
        };
        buffer.breaks = line_starts(&buffer.text, 0).collect();
        buffer.widest = buffer.widest_of(0..buffer.line_count());
        buffer
    }

    pub fn into_text(self) -> String {
        self.text
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn line_count(&self) -> usize {
        self.breaks.len() + 1
    }

    pub fn widest_line(&self) -> usize {
        self.widest
    }

    /// The bytes of a line without its line break. Lines count from 0.
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let start = match line {
            0 => 0,
            _ => self.breaks[line - 1],
        };
        let end = self.breaks.get(line).map_or(self.text.len(), |b| b - 1);
        start..end
    }

    pub fn line(&self, line: usize) -> &str {
        &self.text[self.line_range(line)]
    }

    pub fn line_of(&self, at: usize) -> usize {
        self.breaks.partition_point(|start| *start <= at)
    }

    /// Replace a part of the text. Returns what was there.
    pub fn replace(&mut self, range: Range<usize>, with: &str) -> String {
        let (first, last) = (self.line_of(range.start), self.line_of(range.end));
        let had_widest = self.widest_of(first..last + 1) >= self.widest;
        let removed = self.text[range.clone()].to_string();
        self.text.replace_range(range.clone(), with);

        let added: Vec<usize> = line_starts(with, range.start).collect();
        let last_now = first + added.len();
        self.breaks.splice(first..last, added);
        for start in &mut self.breaks[last_now..] {
            *start = *start + with.len() - removed.len();
        }
        let widest_now = self.widest_of(first..last_now + 1);
        self.widest = if widest_now >= self.widest || !had_widest {
            self.widest.max(widest_now)
        } else {
            self.widest_of(0..self.line_count())
        };
        removed
    }

    fn widest_of(&self, lines: Range<usize>) -> usize {
        lines.fold(0, |widest, line| {
            let range = self.line_range(line);
            // A line has no more characters than bytes, so most lines need no
            // counting.
            if range.len() <= widest {
                widest
            } else {
                widest.max(self.text[range].chars().count())
            }
        })
    }
}

fn line_starts(text: &str, base: usize) -> impl Iterator<Item = usize> + '_ {
    text.match_indices('\n').map(move |(at, _)| base + at + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The index after an edit must be the one of a new buffer.
    fn check(buffer: &Buffer) {
        let fresh = Buffer::new(buffer.text.clone());
        assert_eq!(buffer.breaks, fresh.breaks, "{:?}", buffer.text);
        assert_eq!(buffer.widest, fresh.widest, "{:?}", buffer.text);
    }

    #[test]
    fn edits_keep_the_index_right() {
        let mut buffer = Buffer::new("one\ntwo two\n\nżółć".into());
        assert_eq!(buffer.line_count(), 4);
        assert_eq!(buffer.widest_line(), 7);
        assert_eq!((buffer.line(1), buffer.line(3)), ("two two", "żółć"));
        assert_eq!((buffer.line_of(3), buffer.line_of(4)), (0, 1));

        assert_eq!(buffer.replace(4..11, "x"), "two two");
        check(&buffer);
        for (range, with) in [(0..0, "a\nb\n"), (2..7, ""), (1..1, "wide wide wide")] {
            buffer.replace(range, with);
            check(&buffer);
        }
        buffer.replace(0..buffer.len(), "");
        check(&buffer);
        assert_eq!(buffer.line_count(), 1);
    }

    #[test]
    fn random_edits_keep_the_index_right() {
        let mut seed = 7u32;
        let mut random = |n: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % n
        };
        let mut buffer = Buffer::new(String::new());
        for _ in 0..3000 {
            let (a, b) = (random(buffer.len() + 1), random(buffer.len() + 1));
            let range = a.min(b)..a.max(b).min(a.min(b) + 6);
            let with = ["", "x", "\n", "ab\ncd", "long line", "\n\n"][random(6)];
            buffer.replace(range, with);
            check(&buffer);
        }
    }
}
