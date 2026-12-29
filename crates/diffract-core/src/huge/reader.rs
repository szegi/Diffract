//! Reading single records back from an indexed file.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::json::Node;

/// Where a record lives in its file.
#[derive(Debug, Clone, Copy)]
pub struct Loc {
    pub offset: u64,
    pub len: u32,
    /// 1-based record number in the file.
    pub ordinal: u64,
}

pub(super) struct Reader {
    file: File,
    buf: Vec<u8>,
    path: PathBuf,
}

impl Reader {
    pub(super) fn open(path: &Path) -> io::Result<Reader> {
        let file =
            File::open(path).map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?;
        Ok(Reader {
            file,
            buf: Vec::new(),
            path: path.to_path_buf(),
        })
    }

    pub(super) fn text(&mut self, loc: Loc) -> io::Result<&str> {
        self.buf.clear();
        self.buf.resize(loc.len as usize, 0);
        let read = self
            .file
            .seek(SeekFrom::Start(loc.offset))
            .and_then(|_| self.file.read_exact(&mut self.buf));
        match (read, std::str::from_utf8(&self.buf)) {
            (Ok(()), Ok(text)) => Ok(text),
            _ => Err(modified(&self.path, loc)),
        }
    }

    pub(super) fn node(&mut self, loc: Loc, lenient: bool) -> io::Result<Node> {
        crate::parse(self.text(loc)?, lenient).map_err(|_| modified(&self.path, loc))
    }
}

/// Indexed records are always readable, unless the file was modified.
fn modified(path: &Path, loc: Loc) -> io::Error {
    io::Error::other(format!(
        "{} changed while it was being compared (record {} can no longer be read)",
        path.display(),
        loc.ordinal
    ))
}
