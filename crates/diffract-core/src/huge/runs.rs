//! Index entries, and the sorted run files they are spilled to.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use super::{Error, Loc};

#[derive(Debug, Clone)]
pub(super) struct Entry {
    pub(super) key: Vec<u8>,
    pub(super) offset: u64,
    pub(super) len: u32,
    pub(super) ordinal: u64,
    pub(super) hash: u64,
}

impl Entry {
    pub(super) fn loc(&self) -> Loc {
        Loc {
            offset: self.offset,
            len: self.len,
            ordinal: self.ordinal,
        }
    }
    pub(super) fn order(&self, other: &Entry) -> Ordering {
        self.key
            .cmp(&other.key)
            .then(self.ordinal.cmp(&other.ordinal))
    }
}

fn write_entry(w: &mut impl Write, e: &Entry) -> io::Result<()> {
    w.write_all(&(e.key.len() as u32).to_le_bytes())?;
    w.write_all(&e.key)?;
    w.write_all(&e.offset.to_le_bytes())?;
    w.write_all(&e.len.to_le_bytes())?;
    w.write_all(&e.ordinal.to_le_bytes())?;
    w.write_all(&e.hash.to_le_bytes())
}

fn read_entry(r: &mut impl BufRead) -> io::Result<Option<Entry>> {
    if r.fill_buf()?.is_empty() {
        return Ok(None);
    }
    fn array<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
        let mut b = [0u8; N];
        r.read_exact(&mut b)?;
        Ok(b)
    }
    let mut key = vec![0u8; u32::from_le_bytes(array(r)?) as usize];
    r.read_exact(&mut key)?;
    Ok(Some(Entry {
        key,
        offset: u64::from_le_bytes(array(r)?),
        len: u32::from_le_bytes(array(r)?),
        ordinal: u64::from_le_bytes(array(r)?),
        hash: u64::from_le_bytes(array(r)?),
    }))
}

/// The sorted index of one file: one in-memory batch, or several run files.
pub(super) enum Runs {
    Memory(Vec<Entry>),
    Files(Vec<PathBuf>),
}

/// An entry that sorts by key and record number (smallest first in a heap).
struct Head(Entry, usize);

impl PartialEq for Head {
    fn eq(&self, o: &Head) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}

impl Eq for Head {}

impl PartialOrd for Head {
    fn partial_cmp(&self, o: &Head) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Head {
    fn cmp(&self, o: &Head) -> Ordering {
        o.0.order(&self.0)
    }
}

/// All entries of one file in key order.
pub(super) struct Merger {
    memory: std::vec::IntoIter<Entry>,
    readers: Vec<BufReader<File>>,
    heap: BinaryHeap<Head>,
}

impl Merger {
    pub(super) fn new(runs: Runs) -> io::Result<Merger> {
        let mut m = Merger {
            memory: Vec::new().into_iter(),
            readers: Vec::new(),
            heap: BinaryHeap::new(),
        };
        match runs {
            Runs::Memory(v) => m.memory = v.into_iter(),
            Runs::Files(paths) => {
                for p in paths {
                    let mut r = BufReader::with_capacity(256 * 1024, File::open(p)?);
                    if let Some(h) = read_entry(&mut r)? {
                        m.heap.push(Head(h, m.readers.len()));
                    }
                    m.readers.push(r);
                }
            }
        }
        Ok(m)
    }

    pub(super) fn next(&mut self) -> io::Result<Option<Entry>> {
        let Some(Head(out, i)) = self.heap.pop() else {
            return Ok(self.memory.next());
        };
        if let Some(h) = read_entry(&mut self.readers[i])? {
            self.heap.push(Head(h, i));
        }
        Ok(Some(out))
    }
}

/// Write entries to a new run file until `next` has no more.
pub(super) fn write_run(
    path: &Path,
    mut next: impl FnMut() -> Result<Option<Entry>, Error>,
) -> Result<(), Error> {
    let failed = |e: io::Error| Error::Failed(format!("Temporary files: {e}"));
    let file = File::create(path).map_err(failed)?;
    let mut w = BufWriter::with_capacity(1 << 20, file);
    while let Some(entry) = next()? {
        write_entry(&mut w, &entry).map_err(failed)?;
    }
    w.flush().map_err(failed)
}
