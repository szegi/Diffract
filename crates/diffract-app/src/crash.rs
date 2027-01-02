//! Writing down what went wrong, for a report about it.

use std::backtrace::Backtrace;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};

/// A longer file starts over.
const MOST_BYTES: u64 = 1 << 20;

/// From now on, add every panic to the file at `path`.
pub fn install(path: PathBuf) {
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if let Err(error) = write(&path, info) {
            log::error!("could not write {}: {error}", path.display());
        }
        usual(info);
    }));
}

fn write(path: &Path, info: &PanicHookInfo) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let is_long = fs::metadata(path).is_ok_and(|meta| meta.len() > MOST_BYTES);
    let mut options = OpenOptions::new();
    options.create(true).write(true);
    let mut file = match is_long {
        true => options.truncate(true).open(path)?,
        false => options.append(true).open(path)?,
    };
    let now = jiff::Zoned::now().strftime("%Y-%m-%d %H:%M:%S");
    let (version, system) = (env!("CARGO_PKG_VERSION"), std::env::consts::OS);
    writeln!(file, "{now}, Diffract {version} on {system}")?;
    writeln!(file, "{info}\n{}\n", Backtrace::force_capture())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_written_down() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new").join("crash.txt");
        install(path.clone());
        let result = panic::catch_unwind(|| panic!("for this test"));
        drop(panic::take_hook());
        assert!(result.is_err());
        let text = fs::read_to_string(path).unwrap();
        assert!(text.contains("for this test") && text.contains(env!("CARGO_PKG_VERSION")));
    }
}
