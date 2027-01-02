use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use crate::{BigFile, Hit, Query, Row, Search};

struct TestFile(PathBuf);

impl TestFile {
    fn new(name: &str, bytes: &[u8]) -> TestFile {
        let name = format!("diffract-bigfile-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, bytes).unwrap();
        TestFile(path)
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

const LONG_WAIT: Duration = Duration::from_secs(30);

fn open(path: &Path) -> BigFile {
    let (send, done) = mpsc::channel();
    let file = BigFile::open(path, move || send.send(()).unwrap()).unwrap();
    done.recv_timeout(LONG_WAIT).unwrap();
    assert!(file.extent().is_complete);
    file
}

fn search(path: &Path, query: &Query) -> Search {
    let (send, done) = mpsc::channel();
    let search = Search::start(path, query.clone(), move || send.send(()).unwrap()).unwrap();
    done.recv_timeout(LONG_WAIT).unwrap();
    assert_eq!(search.error(), None);
    search
}

fn hits(search: &Search) -> Vec<Hit> {
    (0..search.kept()).map(|i| search.hit(i).unwrap()).collect()
}

/// Lines of all sorts of lengths, larger than several blocks.
fn mixed_text() -> String {
    let mut text = String::new();
    let mut seed = 7_u64;
    while text.len() < 10_000_000 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let length = match seed >> 60 {
            0 => 0,
            1 => 4096,
            2 => 4097,
            3 => 40_000,
            _ => (seed >> 40) as usize % 300,
        };
        let filling = ["łąka ", "{\"id\":1,", "🚀", "x"][(seed >> 33) as usize % 4];
        let start = text.len();
        while text.len() - start < length {
            text.push_str(filling);
        }
        if seed >> 50 & 31 == 0 {
            text.push_str("Needle");
        }
        text.push_str(if seed >> 45 & 7 == 0 { "\r\n" } else { "\n" });
    }
    text.push_str("the end");
    text
}

#[test]
fn rows_put_together_are_the_file() {
    let text = mixed_text();
    let test = TestFile::new("rows", text.as_bytes());
    let file = open(&test.0);
    let extent = file.extent();
    assert_eq!(extent.lines, text.lines().count() as u64);
    assert_eq!(extent.bytes_read, text.len() as u64);

    let all = file.rows(0..u64::MAX).unwrap();
    assert_eq!(all.len() as u64, extent.rows);
    let mut lines = vec![String::new()];
    for row in &all {
        assert!(row.text.len() <= 4096 && !row.text.contains('\u{fffd}'));
        assert!(text[row.offset as usize..].starts_with(&row.text));
        assert_eq!(row.line as usize, lines.len() - 1);
        lines.last_mut().unwrap().push_str(&row.text);
        if !row.is_cut {
            lines.push(String::new());
        }
    }
    lines.pop();
    assert!(lines.iter().eq(text.lines()));

    // Any part is the same as that part of the whole, and is found again.
    for at in (0..all.len()).step_by(997) {
        let row = &all[at];
        let part = file.rows(at as u64..at as u64 + 3).unwrap();
        assert_eq!(part, all[at..(at + 3).min(all.len())]);
        assert_eq!(file.row_at(row.offset).unwrap(), at as u64);
        let last_byte = row.offset + (row.text.len() as u64).saturating_sub(1);
        assert_eq!(file.row_at(last_byte).unwrap(), at as u64);
        let first = all.iter().position(|r| r.line == row.line).unwrap();
        assert_eq!(file.row_of_line(row.line).unwrap(), first as u64);
    }
    assert_eq!(file.row_of_line(u64::MAX).unwrap(), extent.rows - 1);
    assert!(!file.has_changed());
}

#[test]
fn one_endless_line_is_cut_after_commas() {
    let text = format!("[{}]", r#"{"id":123,"name":"Ann"},"#.repeat(20_000));
    let test = TestFile::new("line", text.as_bytes());
    let file = open(&test.0);
    assert_eq!(file.extent().lines, 1);
    let rows = file.rows(500..503).unwrap();
    let is_piece = |row: &Row| row.is_continued && row.is_cut && row.text.ends_with(',');
    assert!(rows.iter().all(is_piece), "{rows:?}");
    assert_eq!(file.row_of_line(0).unwrap(), 0);
    assert_eq!(file.row_of_line(9).unwrap(), 0);
}

#[test]
fn small_and_odd_files() {
    let rows = |name: &str, bytes: &[u8]| -> Vec<String> {
        let test = TestFile::new(name, bytes);
        let rows = open(&test.0).rows(0..10).unwrap();
        rows.into_iter().map(|row| row.text).collect()
    };
    assert_eq!(rows("empty", b""), [""; 0]);
    assert_eq!(rows("bom", b"\xEF\xBB\xBF{}\n"), ["{}"]);
    assert_eq!(rows("bytes", b"a\xFFb\n\nc"), ["a\u{fffd}b", "", "c"]);
    let utf16 = TestFile::new("utf16", b"\xFF\xFE{\0}\0");
    assert!(BigFile::open(&utf16.0, || {}).is_err());
}

#[test]
fn finds_what_a_simple_search_finds() {
    let text = mixed_text();
    let test = TestFile::new("search", text.as_bytes());
    for (needle, is_regex, match_case) in [
        ("needle", false, false),
        ("Needle", false, true),
        ("^Needle$", true, true),
        (r"\bneedle\b", true, false),
        ("ąka ł", false, true),
    ] {
        let query = Query::new(needle, is_regex, match_case).unwrap();
        let search = search(&test.0, &query);
        let mut expected = Vec::new();
        let mut offset = 0;
        for (number, line) in text.split_inclusive('\n').enumerate() {
            let content = line.trim_end_matches(['\n', '\r']);
            for hit in query.find_in(content) {
                expected.push(Hit {
                    offset: (offset + hit.start) as u64,
                    length: hit.len() as u32,
                    line: number as u64,
                });
            }
            offset += line.len();
        }
        assert!(!expected.is_empty(), "{needle}");
        assert_eq!(search.total(), expected.len() as u64, "{needle}");
        expected.truncate(crate::MAX_HITS);
        assert!(hits(&search) == expected, "{needle}");
    }
}

#[test]
fn hits_across_blocks_and_line_breaks() {
    // One line of several blocks, with hits at every place in them.
    let text = "abcdefg,".repeat(1_300_000);
    let test = TestFile::new("blocks", text.as_bytes());
    let query = Query::new("defg,abcdefg,a", false, true).unwrap();
    assert_eq!(search(&test.0, &query).total(), 649_999);

    let test = TestFile::new("breaks", b"one  \n  two\nthree");
    let query = Query::new(r"\s+", true, true).unwrap();
    let found: Vec<_> = hits(&search(&test.0, &query))
        .iter()
        .map(|hit| (hit.offset, hit.length, hit.line))
        .collect();
    assert_eq!(found, [(3, 2, 0), (6, 2, 1)]);
}

#[test]
fn a_hit_stays_in_its_line() {
    let found = |text: &[u8], pattern: &str| -> Vec<(u64, u32, u64)> {
        let test = TestFile::new("lines", text);
        let query = Query::new(pattern, true, true).unwrap();
        let hits = hits(&search(&test.0, &query));
        let parts = hits.iter().map(|hit| (hit.offset, hit.length, hit.line));
        parts.collect()
    };
    // The first `a` has its `b` only in the next line.
    assert_eq!(
        found(b"a1\n2b a3b\r\nab", "a[^b]*b"),
        [(6, 3, 1), (11, 2, 2)]
    );
    assert_eq!(found(b"one \nb two b", r"e\s+b"), []);
    assert_eq!(found(b"one\r\ntwo\r\n", "[^~]+"), [(0, 3, 0), (5, 3, 1)]);
    assert_eq!(found(b"\xEF\xBB\xBFab\nab", "^ab$"), [(3, 2, 0), (6, 2, 1)]);
}

#[test]
fn a_pattern_that_matches_everything_is_fast_and_can_be_stopped() {
    let text = "some words in a line\n".repeat(1_000_000);
    let test = TestFile::new("everything", text.as_bytes());
    let started = std::time::Instant::now();
    let query = Query::new("[^~]+", true, true).unwrap();
    assert_eq!(search(&test.0, &query).total(), 1_000_000);
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());

    let search = Search::start(&test.0, query, || {}).unwrap();
    search.stop();
    while !search.is_done() {
        std::thread::yield_now();
    }
    assert!(search.total() < 1_000_000);
}

#[test]
fn a_wrong_pattern_is_explained() {
    let error = Query::new("(a", true, true).unwrap_err();
    assert_eq!(error, "unclosed group");
}

#[test]
fn notices_that_the_file_changed() {
    let test = TestFile::new("changed", b"{}\n");
    let file = open(&test.0);
    std::fs::write(&test.0, b"{}\n{}\n").unwrap();
    assert!(file.has_changed());
}
