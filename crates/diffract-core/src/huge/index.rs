//! Indexing one file.

use std::fs::File;
use std::io::{self, BufReader};
use std::path::PathBuf;

use super::key::{key_bytes, lookup};
use super::runs::{write_run, Entry, Merger, Runs};
use super::scan::{detect, Scanner};
use super::work_dir::WorkDir;
use super::{Config, Error, FileSummary, Progress};
use crate::diff::{Cmp, Options};
use crate::json::Node;
use crate::side::Side;

/// A batch is spilled when it holds this many bytes of entries, or
/// `Config::batch` entries.
const BATCH_BYTES: usize = 64 << 20;

/// Run files merged at once (operating systems limit open files).
const FAN_IN: usize = 64;

pub(super) struct IndexedFile {
    pub(super) runs: Runs,
    /// Complete except for `duplicates`, which joining finds.
    pub(super) summary: FileSummary,
}

pub(super) fn index_file(
    side: Side,
    cfg: &Config,
    cmp: &Cmp,
    work: &WorkDir,
    progress: &Progress,
) -> Result<IndexedFile, Error> {
    let path = &cfg.files[side];
    let fail = |e: io::Error| Error::Failed(format!("{}: {e}", path.display()));
    let file = File::open(path).map_err(fail)?;
    let bytes = file.metadata().map_or(0, |m| m.len());
    let counter = &progress.files[side];
    counter.set_bytes(bytes);
    let format = detect(path).map_err(fail)?;
    let file = BufReader::with_capacity(1 << 20, file);
    let mut scanner = Scanner::new(file, format, cfg.opts.lenient).map_err(fail)?;

    let mut indexer = Indexer {
        side,
        cfg,
        cmp,
        spill: Spill::new(side, cfg.batch, work, progress),
        invalid: 0,
        first_error: None,
        no_key: 0,
    };
    let mut record = Vec::new();
    while let Some(offset) = scanner.next(&mut record).map_err(fail)? {
        progress.check_cancelled()?;
        let ordinal = scanner.ordinal;
        if ordinal % 256 == 0 || record.len() > 1 << 16 {
            counter.set_read(scanner.pos, ordinal);
        }
        indexer.add(&record, offset, ordinal)?;
    }
    counter.set_read(bytes, scanner.ordinal);

    let summary = FileSummary {
        path: path.clone(),
        format,
        bytes,
        records: scanner.ordinal - indexer.invalid,
        invalid: indexer.invalid,
        first_error: indexer.first_error,
        problem: scanner.problem.take(),
        no_key: indexer.no_key,
        duplicates: 0,
    };
    Ok(IndexedFile {
        runs: indexer.spill.finish()?,
        summary,
    })
}

/// Make a parsed record ready for comparing.
pub(super) fn prepare(n: &mut Node, opts: &Options) {
    if opts.decode_strings {
        crate::decode::decode_tree(n);
    }
    crate::sort::apply(n, &opts.sort_rules);
}

struct Indexer<'c> {
    side: Side,
    cfg: &'c Config,
    cmp: &'c Cmp<'c>,
    spill: Spill<'c>,
    invalid: u64,
    first_error: Option<String>,
    no_key: u64,
}

impl Indexer<'_> {
    fn add(&mut self, record: &[u8], offset: u64, ordinal: u64) -> Result<(), Error> {
        let parsed = match std::str::from_utf8(record) {
            Ok(text) => crate::parse(text, self.cfg.opts.lenient).map_err(|e| e.message),
            Err(_) => Err("not valid UTF-8".to_string()),
        };
        let mut node = match parsed {
            Ok(node) => node,
            Err(e) => {
                self.invalid += 1;
                self.first_error
                    .get_or_insert_with(|| format!("Record {ordinal}: {e}"));
                return Ok(());
            }
        };
        prepare(&mut node, &self.cfg.opts);
        let key = self.key(&node, ordinal);
        self.spill.add(Entry {
            key,
            offset,
            len: record.len() as u32,
            ordinal,
            hash: self.cmp.hash(&node, &mut Vec::new()),
        })
    }

    /// The first byte keeps the different kinds of keys apart.
    fn key(&mut self, node: &Node, ordinal: u64) -> Vec<u8> {
        let mut key = Vec::new();
        if self.cfg.key.is_empty() {
            key.push(b'p');
            key.extend_from_slice(&ordinal.to_be_bytes());
        } else if let Some(value) = lookup(node, &self.cfg.key) {
            key_bytes(value, self.cmp, &mut key);
        } else {
            // Never paired: the side is part of the key.
            self.no_key += 1;
            key.push(b'x');
            key.push(self.side as u8);
            key.extend_from_slice(&ordinal.to_be_bytes());
        }
        key
    }
}

/// Collects entries in memory and writes them to run files when there are
/// too many.
struct Spill<'c> {
    side: Side,
    work: &'c WorkDir,
    progress: &'c Progress,
    max_entries: usize,
    batch: Vec<Entry>,
    batch_bytes: usize,
    runs: Vec<PathBuf>,
    files_written: usize,
}

fn temporary(e: io::Error) -> Error {
    Error::Failed(format!("Temporary files: {e}"))
}

impl<'c> Spill<'c> {
    fn new(side: Side, max_entries: usize, work: &'c WorkDir, progress: &'c Progress) -> Spill<'c> {
        Spill {
            side,
            work,
            progress,
            max_entries,
            batch: Vec::new(),
            batch_bytes: 0,
            runs: Vec::new(),
            files_written: 0,
        }
    }

    fn add(&mut self, entry: Entry) -> Result<(), Error> {
        self.batch_bytes += entry.key.len() + std::mem::size_of::<Entry>() + 16;
        self.batch.push(entry);
        if self.batch.len() >= self.max_entries || self.batch_bytes >= BATCH_BYTES {
            self.write_batch()?;
        }
        Ok(())
    }

    fn sorted_batch(&mut self) -> Vec<Entry> {
        self.batch_bytes = 0;
        let mut batch = std::mem::take(&mut self.batch);
        batch.sort_unstable_by(|a, b| a.order(b));
        batch
    }

    fn write_batch(&mut self) -> Result<(), Error> {
        let mut entries = self.sorted_batch().into_iter();
        let path = self.next_file();
        write_run(&path, || Ok(entries.next()))?;
        self.runs.push(path);
        Ok(())
    }

    fn next_file(&mut self) -> PathBuf {
        self.files_written += 1;
        let side = match self.side {
            Side::Left => "left",
            Side::Right => "right",
        };
        self.work.run_file(side, self.files_written)
    }

    fn finish(mut self) -> Result<Runs, Error> {
        if self.runs.is_empty() {
            return Ok(Runs::Memory(self.sorted_batch()));
        }
        if !self.batch.is_empty() {
            self.write_batch()?;
        }
        while self.runs.len() > FAN_IN {
            self.merge_some()?;
        }
        Ok(Runs::Files(self.runs))
    }

    /// Merge the oldest runs into one, so that few enough are left to open
    /// them all at once.
    fn merge_some(&mut self) -> Result<(), Error> {
        let group: Vec<PathBuf> = self.runs.drain(..FAN_IN).collect();
        let merged = self.next_file();
        let mut entries = Merger::new(Runs::Files(group.clone())).map_err(temporary)?;
        write_run(&merged, || {
            self.progress.check_cancelled()?;
            entries.next().map_err(temporary)
        })?;
        drop(entries);
        self.runs.push(merged);
        for path in group {
            let _ = std::fs::remove_file(path);
        }
        Ok(())
    }
}
