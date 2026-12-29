use std::fs::{File, Metadata};
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::index::{Extent, Index, Mark};
use crate::rows::{first_row, LOOKAHEAD};

/// Bytes read at once while looking for a row.
const STEP: usize = 64 << 10;

/// A file that is shown without loading it. Reading it for the index stops
/// when this is dropped.
pub struct BigFile {
    path: PathBuf,
    version: Version,
    index: Arc<Index>,
}

/// Tells whether a file was written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Version {
    size: u64,
    modified: Option<SystemTime>,
}

/// A line, or a piece of a very long one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Where it starts in the file.
    pub offset: u64,
    /// The line it belongs to, counted from 0.
    pub line: u64,
    /// It continues the line of the row before.
    pub is_continued: bool,
    /// Its line goes on in the next row.
    pub is_cut: bool,
    /// Without the line break. Bytes that are not UTF-8 are replaced.
    pub text: String,
}

impl BigFile {
    /// Open a file and start reading it in the background. `on_done` is
    /// called on that thread when all of it is known.
    pub fn open(path: &Path, on_done: impl FnOnce() + Send + 'static) -> io::Result<BigFile> {
        let mut file = File::open(path)?;
        let version = Version::of(&file.metadata()?);
        let start = Mark {
            offset: text_start(&mut file)?,
            ..Mark::default()
        };
        let index = Arc::new(Index::new(start));
        let shared = index.clone();
        std::thread::Builder::new()
            .name("diffract-index".into())
            .spawn(move || {
                shared.build(&mut file, start);
                on_done();
            })?;
        Ok(BigFile {
            path: path.to_path_buf(),
            version,
            index,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn size(&self) -> u64 {
        self.version.size
    }

    /// What is known by now. It grows until it is complete.
    pub fn extent(&self) -> Extent {
        self.index.extent()
    }

    /// Whether another program wrote to the file since it was opened.
    pub fn has_changed(&self) -> bool {
        let now = std::fs::metadata(&self.path);
        now.map_or(true, |now| Version::of(&now) != self.version)
    }

    /// Read some rows. There are fewer at the end of the file.
    pub fn rows(&self, range: Range<u64>) -> io::Result<Vec<Row>> {
        let mut rows = Vec::new();
        self.for_each_row(range, |row| {
            rows.push(row);
            true
        })?;
        Ok(rows)
    }

    /// Read rows one by one for as long as `take` returns true.
    pub fn for_each_row(
        &self,
        range: Range<u64>,
        mut take: impl FnMut(Row) -> bool,
    ) -> io::Result<()> {
        let mark = self.index.mark_before(|mark| mark.row <= range.start);
        self.walk(mark, |at, bytes, is_cut| {
            if at.row >= range.end {
                return false;
            }
            at.row < range.start || take(Row::new(at, bytes, is_cut))
        })
    }

    /// The row that holds a byte of the file; the last one for bytes past
    /// the end. Where the index is not made yet, this reads up to there.
    pub fn row_at(&self, offset: u64) -> io::Result<u64> {
        let mark = self.index.mark_before(|mark| mark.offset <= offset);
        let mut found = mark.row;
        self.walk(mark, |at, _, _| {
            if at.offset <= offset {
                found = at.row;
            }
            at.offset <= offset
        })?;
        Ok(found)
    }

    /// The first row of a line, counted from 0; the last line when there
    /// are fewer.
    pub fn row_of_line(&self, line: u64) -> io::Result<u64> {
        let extent = self.extent();
        let line = if extent.is_complete {
            line.min(extent.lines.saturating_sub(1))
        } else {
            line
        };
        // A mark inside the line would skip its beginning.
        let mark = self
            .index
            .mark_before(|mark| mark.line < line || (mark.line == line && !mark.in_long));
        let mut found = mark.row;
        self.walk(mark, |at, _, _| {
            if at.line <= line && !at.in_long {
                found = at.row;
            }
            at.line < line
        })?;
        Ok(found)
    }

    /// The bytes in a part of the file.
    pub fn excerpt(&self, range: Range<u64>) -> io::Result<Vec<u8>> {
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(range.start))?;
        let mut bytes = Vec::new();
        file.take(range.end.saturating_sub(range.start))
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Go from row to row for as long as `visit` returns true. It gets the
    /// start of the row, its bytes, and whether its line goes on after it.
    fn walk(
        &self,
        start: Mark,
        mut visit: impl FnMut(Mark, &[u8], bool) -> bool,
    ) -> io::Result<()> {
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(start.offset))?;
        let mut buffer = Vec::with_capacity(STEP + LOOKAHEAD);
        let mut next = start;
        loop {
            let read = (&mut file).take(STEP as u64).read_to_end(&mut buffer)?;
            let is_end = read == 0;
            let mut at = 0;
            while at < buffer.len() && (is_end || buffer.len() - at >= LOOKAHEAD) {
                let cut = first_row(&buffer[at..], next.in_long);
                if !visit(next, &buffer[at..at + cut.length], cut.is_cut) {
                    return Ok(());
                }
                at += cut.length;
                next = next.after(cut.length, cut.is_cut);
            }
            if is_end {
                return Ok(());
            }
            buffer.drain(..at);
        }
    }
}

impl Drop for BigFile {
    fn drop(&mut self) {
        self.index.stop();
    }
}

impl Version {
    fn of(meta: &Metadata) -> Version {
        Version {
            size: meta.len(),
            modified: meta.modified().ok(),
        }
    }
}

impl Row {
    fn new(at: Mark, bytes: &[u8], is_cut: bool) -> Row {
        let text = bytes.strip_suffix(b"\n").unwrap_or(bytes);
        let text = text.strip_suffix(b"\r").unwrap_or(text);
        Row {
            offset: at.offset,
            line: at.line,
            is_continued: at.in_long,
            is_cut,
            text: String::from_utf8_lossy(text).into_owned(),
        }
    }
}

/// Where the text begins, after a byte order mark.
fn text_start(file: &mut File) -> io::Result<u64> {
    let mut first = Vec::new();
    file.take(3).read_to_end(&mut first)?;
    match first[..] {
        [0xEF, 0xBB, 0xBF] => Ok(3),
        [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "UTF-16 files of this size are not supported; save it as UTF-8 first",
        )),
        _ => Ok(0),
    }
}
