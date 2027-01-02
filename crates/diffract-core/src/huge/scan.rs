//! Splitting a file into records.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;

/// Records are parsed whole, so one record has to fit in memory comfortably.
const MAX_RECORD: usize = 32 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Ndjson,
    Array,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Ndjson => "NDJSON",
            Format::Array => "JSON array",
        }
    }
}

fn too_large(ordinal: u64) -> io::Error {
    io::Error::other(format!(
        "record {} is larger than {} MB. Large-file mode compares many records of moderate size; open a single big document in the editors instead",
        ordinal,
        MAX_RECORD >> 20
    ))
}

/// Tracks strings and brackets while scanning raw JSON bytes.
#[derive(Default)]
struct Nesting {
    depth: i64,
    in_str: bool,
    esc: bool,
}

impl Nesting {
    /// Returns true when `b` is outside any string.
    #[inline]
    fn step(&mut self, b: u8) -> bool {
        if self.in_str {
            if self.esc {
                self.esc = false;
            } else if b == b'\\' {
                self.esc = true;
            } else if b == b'"' {
                self.in_str = false;
            }
            return false;
        }
        match b {
            b'"' => {
                self.in_str = true;
                return false;
            }
            b'{' | b'[' => self.depth += 1,
            b'}' | b']' => self.depth -= 1,
            _ => {}
        }
        true
    }
}

/// Skip a byte order mark and leading white space.
fn skip_start(r: &mut impl BufRead) -> io::Result<u64> {
    let mut pos = 0u64;
    let bom = r.fill_buf()?;
    if bom.starts_with(&[0xFF, 0xFE]) || bom.starts_with(&[0xFE, 0xFF]) {
        return Err(io::Error::other(
            "the file is UTF-16 text. Save it as UTF-8 to compare it here",
        ));
    }
    if bom.starts_with(&[0xEF, 0xBB, 0xBF]) {
        r.consume(3);
        pos = 3;
    }
    Ok(pos + skip_space(r)?)
}

fn skip_space(r: &mut impl BufRead) -> io::Result<u64> {
    let mut n = 0u64;
    loop {
        let buf = r.fill_buf()?;
        let ws = buf.iter().take_while(|b| b.is_ascii_whitespace()).count();
        let all = ws == buf.len();
        r.consume(ws);
        n += ws as u64;
        if !all || ws == 0 {
            return Ok(n);
        }
    }
}

/// NDJSON or one big array? Lines may hold arrays themselves, so look at
/// whether the first value ends on the first line with more lines after it.
pub(super) fn detect(path: &Path) -> io::Result<Format> {
    let mut r = BufReader::with_capacity(1 << 20, File::open(path)?);
    skip_start(&mut r)?;
    let first = match r.fill_buf()?.first() {
        Some(b @ (b'[' | b'{')) => *b,
        _ => return Ok(Format::Ndjson),
    };
    let mut line = Vec::new();
    r.by_ref()
        .take(MAX_RECORD as u64)
        .read_until(b'\n', &mut line)?;
    let mut nest = Nesting::default();
    let closed = line.iter().position(|&b| nest.step(b) && nest.depth <= 0);
    skip_space(&mut r)?;
    let next = r.fill_buf()?.first().copied();
    match (first, closed) {
        (b'[', Some(end)) if next.is_some() && line[end + 1..].iter().all(|b| b.is_ascii_whitespace()) => Ok(Format::Ndjson),
        (b'[', _) => Ok(Format::Array),
        (_, None) if !matches!(next, None | Some(b'{') | Some(b'[')) => Err(io::Error::other(
            "this is a single JSON document, not a list of records. Large-file mode needs one record per line (NDJSON) or a top-level array; open this file in the editors instead",
        )),
        _ => Ok(Format::Ndjson),
    }
}

pub(super) struct Scanner<R: BufRead> {
    pub(super) r: R,
    pub(super) pos: u64,
    pub(super) format: Format,
    pub(super) lenient: bool,
    pub(super) ordinal: u64,
    pub(super) finished: bool,
    /// The array is malformed around its elements; the comparison goes on
    /// with what could be read, and this is reported.
    pub(super) problem: Option<String>,
}

impl<R: BufRead> Scanner<R> {
    pub(super) fn new(mut r: R, format: Format, lenient: bool) -> io::Result<Scanner<R>> {
        let mut pos = skip_start(&mut r)?;
        if format == Format::Array {
            r.consume(1); // the opening bracket
            pos += 1;
        }
        Ok(Scanner {
            r,
            pos,
            format,
            lenient,
            ordinal: 0,
            finished: false,
            problem: None,
        })
    }

    fn note(&mut self, text: String) {
        self.problem.get_or_insert(text);
    }

    /// Fill `buf` with the next record; returns its offset.
    pub(super) fn next(&mut self, buf: &mut Vec<u8>) -> io::Result<Option<u64>> {
        buf.clear();
        if self.finished {
            return Ok(None);
        }
        let at = match self.format {
            Format::Ndjson => self.next_line(buf)?,
            Format::Array => self.next_element(buf)?,
        };
        if at.is_some() {
            self.ordinal += 1;
        } else {
            self.finished = true;
        }
        Ok(at)
    }

    fn next_line(&mut self, buf: &mut Vec<u8>) -> io::Result<Option<u64>> {
        loop {
            let start = self.pos;
            let n = self
                .r
                .by_ref()
                .take(MAX_RECORD as u64 + 1)
                .read_until(b'\n', buf)?;
            if n == 0 {
                return Ok(None);
            }
            if n > MAX_RECORD {
                return Err(too_large(self.ordinal + 1));
            }
            self.pos += n as u64;
            if buf.iter().any(|b| !b.is_ascii_whitespace()) {
                return Ok(Some(start));
            }
            buf.clear();
        }
    }

    /// Next byte after white space, not consumed.
    fn peek(&mut self) -> io::Result<Option<u8>> {
        self.pos += skip_space(&mut self.r)?;
        Ok(self.r.fill_buf()?.first().copied())
    }

    fn bump(&mut self) {
        self.r.consume(1);
        self.pos += 1;
    }

    /// The file ended within the array, after this many whole records.
    fn cut_short(&mut self, records: u64) {
        self.note(format!(
            "The array is never closed, so the file may be cut short (after record {records})"
        ));
    }

    /// Go to the next element or the end of the array: past one comma, and
    /// past what does not belong there.
    fn skip_separators(&mut self) -> io::Result<()> {
        let place = match self.ordinal {
            0 => "before record 1".to_string(),
            n => format!("after record {n}"),
        };
        let mut needs_comma = self.ordinal > 0;
        loop {
            match self.peek()? {
                Some(b',') if needs_comma => {
                    needs_comma = false;
                    self.bump();
                    if self.peek()? == Some(b']') && !self.lenient {
                        self.note("There is a comma after the last element".to_string());
                    }
                }
                Some(b',') => {
                    self.bump();
                    self.note(format!("There is an empty element {place}"));
                }
                Some(b'}') => {
                    self.bump();
                    self.note(format!("There is a closing brace too many {place}"));
                }
                _ => return Ok(()),
            }
        }
    }

    fn next_element(&mut self, buf: &mut Vec<u8>) -> io::Result<Option<u64>> {
        self.skip_separators()?;
        match self.peek()? {
            None => {
                self.cut_short(self.ordinal);
                return Ok(None);
            }
            Some(b']') => {
                self.bump();
                if self.peek()?.is_some() {
                    self.note(format!("There is more content after the end of the array (byte {}); it was not compared", self.pos));
                }
                return Ok(None);
            }
            Some(_) => {}
        }
        let start = self.pos;
        let mut nest = Nesting::default();
        loop {
            let chunk = self.r.fill_buf()?;
            if chunk.is_empty() {
                // A partial last element is handed out and will count as invalid
                // unless it happens to be complete.
                let is_complete = nest.depth == 0 && !nest.in_str;
                self.cut_short(self.ordinal + u64::from(is_complete));
                return Ok(Some(start));
            }
            let end = chunk
                .iter()
                .position(|&b| nest.step(b) && (nest.depth < 0 || (nest.depth == 0 && b == b',')));
            let take = end.unwrap_or(chunk.len());
            if buf.len() + take > MAX_RECORD {
                return Err(too_large(self.ordinal + 1));
            }
            buf.extend_from_slice(&chunk[..take]);
            self.r.consume(take);
            self.pos += take as u64;
            if end.is_some() {
                return Ok(Some(start));
            }
        }
    }
}
