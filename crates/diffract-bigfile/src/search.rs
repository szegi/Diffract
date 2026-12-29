//! Finding text in a whole file, in the background.

use std::fs::File;
use std::io::{self, Read};
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use regex::bytes::{Regex, RegexBuilder};

/// Hits that are kept. The others are only counted.
pub const MAX_HITS: usize = 100_000;

const BLOCK: usize = 4 << 20;

/// How far a hit may reach in a line that is longer than a block.
const OVERLAP: usize = 64 << 10;

/// Bytes kept before the place to go on from, so that `\b` and `^` still
/// see what is before them.
const CONTEXT: usize = 8;

/// What to look for. A hit is always within one line.
#[derive(Debug, Clone)]
pub struct Query(Regex);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub offset: u64,
    pub length: u32,
    /// Counted from 0.
    pub line: u64,
}

/// A running or finished search. Dropping it stops it.
pub struct Search(Arc<Shared>);

#[derive(Default)]
struct Shared {
    stopped: AtomicBool,
    is_done: AtomicBool,
    bytes_read: AtomicU64,
    total: AtomicU64,
    found: Mutex<Found>,
}

#[derive(Default)]
struct Found {
    hits: Vec<Hit>,
    error: Option<String>,
}

impl Query {
    /// `text` is taken literally unless `is_regex`. The error says what is
    /// wrong with a pattern.
    pub fn new(text: &str, is_regex: bool, match_case: bool) -> Result<Query, String> {
        let pattern = if is_regex {
            text.to_string()
        } else {
            regex::escape(text)
        };
        let built = RegexBuilder::new(&pattern)
            .case_insensitive(!match_case)
            .multi_line(true)
            .crlf(true)
            .build();
        built.map(Query).map_err(|error| {
            let text = error.to_string();
            let last = text.lines().last().unwrap_or_default();
            last.trim_start_matches("error: ").to_string()
        })
    }

    /// Where it appears in a piece of text.
    pub fn find_in(&self, text: &str) -> Vec<Range<usize>> {
        let hits = self.0.find_iter(text.as_bytes()).map(|hit| hit.range());
        // A pattern can match single bytes, but text is cut by characters.
        hits.filter(|hit| !hit.is_empty() && text.get(hit.clone()).is_some())
            .collect()
    }
}

impl Search {
    /// `on_done` is called on the search's thread at the end.
    pub fn start(
        path: &Path,
        query: Query,
        on_done: impl FnOnce() + Send + 'static,
    ) -> io::Result<Search> {
        let file = File::open(path)?;
        let shared = Arc::new(Shared::default());
        let search = Search(shared.clone());
        std::thread::Builder::new()
            .name("diffract-search".into())
            .spawn(move || {
                if let Err(error) = shared.run(file, &query.0) {
                    shared.found().error = Some(error.to_string());
                }
                shared.is_done.store(true, Ordering::Release);
                on_done();
            })?;
        Ok(search)
    }

    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.stopped.load(Ordering::Relaxed)
    }

    pub fn is_done(&self) -> bool {
        self.0.is_done.load(Ordering::Acquire)
    }

    pub fn bytes_read(&self) -> u64 {
        self.0.bytes_read.load(Ordering::Relaxed)
    }

    /// All hits so far, also those that are not kept.
    pub fn total(&self) -> u64 {
        self.0.total.load(Ordering::Relaxed)
    }

    /// How many hits can be asked for.
    pub fn kept(&self) -> usize {
        self.0.found().hits.len()
    }

    pub fn hit(&self, index: usize) -> Option<Hit> {
        self.0.found().hits.get(index).copied()
    }

    /// The first kept hit that starts at or after a place in the file.
    pub fn first_from(&self, offset: u64) -> Option<usize> {
        let found = self.0.found();
        let index = found.hits.partition_point(|hit| hit.offset < offset);
        (index < found.hits.len()).then_some(index)
    }

    pub fn error(&self) -> Option<String> {
        self.0.found().error.clone()
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Shared {
    fn found(&self) -> MutexGuard<'_, Found> {
        // Hits are only ever appended, so they are whole at any time.
        self.found.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn run(&self, mut file: File, regex: &Regex) -> io::Result<()> {
        let mut buffer = Vec::with_capacity(BLOCK * 2);
        // Where in the file the buffer starts, and where in the buffer to
        // go on searching.
        let mut base = 0;
        let mut from = 0;
        let mut lines = LineCounter::default();
        while !self.stopped.load(Ordering::Relaxed) {
            let read = (&mut file).take(BLOCK as u64).read_to_end(&mut buffer)?;
            let is_end = read == 0;
            let limit = if is_end {
                buffer.len()
            } else {
                searchable(&buffer, from)
            };
            let mut hits = Vec::new();
            let mut total = 0;
            while let Some(hit) = next_hit(regex, &buffer, from, limit) {
                from = hit.end;
                total += 1;
                if self.total.load(Ordering::Relaxed) + total <= MAX_HITS as u64 {
                    hits.push(Hit {
                        offset: base + hit.start as u64,
                        length: hit.len() as u32,
                        line: lines.count_to(&buffer, base, hit.start),
                    });
                }
            }
            lines.count_to(&buffer, base, limit.max(from));
            from = from.max(limit);
            self.found().hits.append(&mut hits);
            self.total.fetch_add(total, Ordering::Relaxed);
            let done = from.saturating_sub(CONTEXT);
            buffer.drain(..done);
            base += done as u64;
            from -= done;
            self.bytes_read.store(base, Ordering::Relaxed);
            if is_end {
                break;
            }
        }
        Ok(())
    }
}

/// Up to where hits may start: later ones could go on in the next block.
fn searchable(buffer: &[u8], from: usize) -> usize {
    match memchr::memrchr(b'\n', &buffer[from..]) {
        Some(at) => from + at + 1,
        None => buffer.len().saturating_sub(OVERLAP).max(from),
    }
}

/// The next hit that starts before `limit`. A pattern that matches a line
/// break is cut there.
fn next_hit(regex: &Regex, buffer: &[u8], from: usize, limit: usize) -> Option<Range<usize>> {
    let mut at = from;
    while at < limit {
        let hit = regex.find_at(buffer, at)?;
        if hit.start() >= limit {
            return None;
        }
        let length = memchr::memchr(b'\n', hit.as_bytes()).unwrap_or(hit.len());
        if length > 0 {
            return Some(hit.start()..hit.start() + length);
        }
        at = hit.start() + 1;
    }
    None
}

/// Counts lines from the start of the file on.
#[derive(Default)]
struct LineCounter {
    offset: u64,
    lines: u64,
}

impl LineCounter {
    /// The number of line breaks before a place in the buffer, which must
    /// not be before the last one asked for.
    fn count_to(&mut self, buffer: &[u8], base: u64, at: usize) -> u64 {
        let from = (self.offset - base) as usize;
        self.lines += memchr::memchr_iter(b'\n', &buffer[from..at]).count() as u64;
        self.offset = base + at as u64;
        self.lines
    }
}
