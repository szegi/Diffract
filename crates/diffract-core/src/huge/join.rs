//! Joining the two indexes and comparing the records that differ.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use super::index::prepare;
use super::key::key_label;
use super::outcome::{Counts, FieldCount, RecordStatus, Sample, SampleChange};
use super::reader::Reader;
use super::runs::{Entry, Merger, Runs};
use super::samples::Samples;
use super::{Config, Error, Progress};
use crate::diff::{self, Change, ChangeKind, Cmp};
use crate::json::{quote, raw_json, Node};
use crate::side::{Side, Sides};

/// Different fields counted at most.
const MAX_FIELDS: usize = 5_000;

/// Fields listed in the result.
const LISTED_FIELDS: usize = 500;

/// Changes kept per listed record; the report has all of them.
const SAMPLE_CHANGES: usize = 8;

const SAMPLE_VALUE: usize = 300;

pub(super) struct Join<'c> {
    cfg: &'c Config,
    cmp: &'c Cmp<'c>,
    readers: Sides<Reader>,
    report: BufWriter<File>,
    counts: Counts,
    fields: HashMap<(ChangeKind, String), u64>,
    samples: Samples,
}

pub(super) struct Found {
    pub(super) counts: Counts,
    pub(super) fields: Vec<FieldCount>,
    pub(super) samples: Vec<Sample>,
}

impl<'c> Join<'c> {
    pub(super) fn new(cfg: &'c Config, cmp: &'c Cmp<'c>, report: &Path) -> io::Result<Join<'c>> {
        Ok(Join {
            cfg,
            cmp,
            readers: Sides::new(
                Reader::open(&cfg.files.left)?,
                Reader::open(&cfg.files.right)?,
            ),
            report: BufWriter::with_capacity(1 << 20, File::create(report)?),
            counts: Counts::default(),
            fields: HashMap::new(),
            samples: Samples::new(cfg.max_samples),
        })
    }

    /// Walk both indexes in key order. Records that share a key are paired in
    /// file order.
    pub(super) fn all(
        &mut self,
        feeds: &mut Sides<Feed>,
        progress: &Progress,
    ) -> Result<(), Error> {
        for step in 1u64.. {
            if step % 1024 == 0 {
                progress.set_keys_joined(step);
            }
            progress.check_cancelled()?;
            let order = match (&feeds.left.head, &feeds.right.head) {
                (None, None) => break,
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (Some(l), Some(r)) => l.key.cmp(&r.key),
            };
            let left = feeds.left.take_if(order != Ordering::Greater)?;
            let right = feeds.right.take_if(order != Ordering::Less)?;
            match (left, right) {
                (Some(l), Some(r)) => self.pair(&l, &r)?,
                (Some(l), None) => self.one_sided(&l, Side::Left)?,
                (None, Some(r)) => self.one_sided(&r, Side::Right)?,
                (None, None) => {}
            }
        }
        Ok(())
    }

    pub(super) fn finish(mut self) -> io::Result<Found> {
        self.report.flush()?;
        let mut fields: Vec<FieldCount> = self
            .fields
            .into_iter()
            .map(|((kind, path), count)| FieldCount { kind, path, count })
            .collect();
        fields.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.path.cmp(&b.path)));
        fields.truncate(LISTED_FIELDS);
        Ok(Found {
            counts: self.counts,
            fields,
            samples: self.samples.finish(),
        })
    }

    /// A record that only one file has.
    fn one_sided(&mut self, e: &Entry, side: Side) -> io::Result<()> {
        let status = match side {
            Side::Left => RecordStatus::Removed,
            Side::Right => RecordStatus::Added,
        };
        match side {
            Side::Left => self.counts.removed += 1,
            Side::Right => self.counts.added += 1,
        }
        let mut record = self.readers[side].node(e.loc(), self.cfg.opts.lenient)?;
        let value = raw_json(&record);
        prepare(&mut record, &self.cfg.opts);
        let key = key_label(&record, &self.cfg.key, e.ordinal);
        writeln!(
            self.report,
            "{{\"key\":{},\"status\":\"{}\",\"record\":{},\"value\":{value}}}",
            quote(&key),
            status.word(),
            e.ordinal,
        )?;
        if self.samples.has_room(status) {
            let mut records = Sides::default();
            records[side] = Some(e.loc());
            self.samples.add(Sample {
                key,
                status,
                records,
                changes: Vec::new(),
                change_count: 0,
            });
        }
        Ok(())
    }

    fn pair(&mut self, l: &Entry, r: &Entry) -> io::Result<()> {
        // (With a tolerance the fingerprint leaves the numbers out.)
        if l.hash == r.hash && self.cfg.opts.number_tolerance <= 0.0 {
            self.counts.same += 1;
            return Ok(());
        }
        let lenient = self.cfg.opts.lenient;
        let mut left = self.readers.left.node(l.loc(), lenient)?;
        let mut right = self.readers.right.node(r.loc(), lenient)?;
        prepare(&mut left, &self.cfg.opts);
        prepare(&mut right, &self.cfg.opts);
        let changes = diff::diff(&left, &right, self.cmp).changes;
        if changes.is_empty() {
            self.counts.same += 1;
            return Ok(());
        }
        self.counts.changed += 1;
        self.count_fields(&changes);
        let key = key_label(&left, &self.cfg.key, l.ordinal);
        let line = report_line(&key, l.ordinal, r.ordinal, &changes);
        self.report.write_all(line.as_bytes())?;
        if self.samples.has_room(RecordStatus::Changed) {
            self.samples.add(Sample {
                key,
                status: RecordStatus::Changed,
                records: Sides::new(Some(l.loc()), Some(r.loc())),
                change_count: changes.len(),
                changes: self.sample_changes(&left, &right, changes),
            });
        }
        Ok(())
    }

    fn count_fields(&mut self, changes: &[Change]) {
        for change in changes {
            let field = (change.kind, crate::path::generalize(change.path()));
            if self.fields.len() < MAX_FIELDS || self.fields.contains_key(&field) {
                *self.fields.entry(field).or_insert(0) += 1;
            }
        }
    }

    /// The first few changes, with values short enough to list.
    fn sample_changes(
        &self,
        left: &Node,
        right: &Node,
        mut changes: Vec<Change>,
    ) -> Vec<SampleChange> {
        let is_long = |v: &Option<String>| v.as_ref().is_some_and(|v| v.len() > SAMPLE_VALUE);
        let mut listed = changes.iter().take(SAMPLE_CHANGES);
        if listed.any(|c| is_long(&c.left_value) || is_long(&c.right_value)) {
            // Again with previews that start near the difference.
            let (mut short, _) = Cmp::new(&self.cfg.opts);
            short.preview = SAMPLE_VALUE;
            changes = diff::diff(left, right, &short).changes;
        }
        changes
            .into_iter()
            .take(SAMPLE_CHANGES)
            .map(|c| SampleChange {
                kind: c.kind,
                path: c.path().to_string(),
                old: c.left_value,
                new: c.right_value,
                delta: c.delta,
            })
            .collect()
    }
}

/// A changed record in the report. Values are JSON, so they go in unquoted.
fn report_line(key: &str, left: u64, right: u64, changes: &[Change]) -> String {
    let mut line = format!(
        "{{\"key\":{},\"status\":\"changed\",\"left\":{left},\"right\":{right},\"changes\":[",
        quote(key),
    );
    for (i, change) in changes.iter().enumerate() {
        if i > 0 {
            line.push(',');
        }
        let (kind, path) = (change.kind.code(), quote(change.path()));
        let _ = write!(line, "{{\"kind\":\"{kind}\",\"path\":{path}");
        if change.right_path != change.left_path && change.kind != ChangeKind::Added {
            if let Some(path) = &change.right_path {
                let _ = write!(line, ",\"newPath\":{}", quote(path));
            }
        }
        for (name, value) in [("old", &change.left_value), ("new", &change.right_value)] {
            let _ = match value {
                None => Ok(()),
                // A new property order is a list of names.
                Some(v) if change.kind == ChangeKind::Reordered => {
                    write!(line, ",\"{name}\":[{v}]")
                }
                Some(v) => write!(line, ",\"{name}\":{v}"),
            };
        }
        line.push('}');
    }
    line.push_str("]}\n");
    line
}

/// Entries of one side in key order, counting repeated keys.
pub(super) struct Feed {
    merger: Merger,
    head: Option<Entry>,
    pub(super) duplicates: u64,
}

impl Feed {
    pub(super) fn new(runs: Runs) -> io::Result<Feed> {
        let mut merger = Merger::new(runs)?;
        let head = merger.next()?;
        Ok(Feed {
            merger,
            head,
            duplicates: 0,
        })
    }

    fn take_if(&mut self, wanted: bool) -> io::Result<Option<Entry>> {
        if !wanted {
            return Ok(None);
        }
        let next = self.merger.next()?;
        if let (Some(a), Some(b)) = (&self.head, &next) {
            self.duplicates += u64::from(a.key == b.key);
        }
        Ok(std::mem::replace(&mut self.head, next))
    }
}
