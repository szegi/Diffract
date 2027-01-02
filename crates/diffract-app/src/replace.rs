//! Writing a file so that the old content survives until the new one is
//! complete on the disk.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use tempfile::{Builder, NamedTempFile, TempPath};

/// Write a file through `write`. When that fails or the program ends halfway,
/// the file at `path` stays as it was.
pub fn replace_file(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), String> {
    replace(path, write).map_err(|error| error.to_string())
}

fn replace(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    // A link stays a link: the file it leads to is replaced.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // Opening it tells whether it may be written at all.
    let old = match OpenOptions::new().write(true).open(&target) {
        Ok(mut old) => {
            let old_meta = old.metadata()?;
            if !old_meta.is_file() {
                // A pipe or a device cannot be replaced.
                return write(&mut old);
            }
            Some((old, old_meta))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let folder = match target.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    let is_new = old.is_none();
    let (mut new, is_beside) = match new_file_in(folder, is_new) {
        Ok(new) => (new, true),
        // The file may be written, but its folder takes no new ones.
        Err(_) if old.is_some() => (new_file_in(&std::env::temp_dir(), is_new)?, false),
        Err(error) => return Err(error),
    };
    write(new.as_file_mut())?;
    new.as_file().sync_all()?;
    let Some((old, old_meta)) = old else {
        new.persist(&target)?;
        return Ok(());
    };
    let can_swap = is_beside
        && !has_other_names(&old, &old_meta)?
        && keep_attributes(new.as_file(), &old_meta)?;
    drop(old);
    // Closes the file, which Windows needs.
    let new = new.into_temp_path();
    if can_swap && swap(&new, &target).is_ok() {
        return Ok(());
    }
    overwrite(new, &target)
}

/// Only its owner may read the file, unless it `is_public`.
#[cfg_attr(not(unix), allow(unused_variables))]
fn new_file_in(folder: &Path, is_public: bool) -> io::Result<NamedTempFile> {
    let mut builder = Builder::new();
    builder.prefix(".diffract-").suffix(".tmp");
    #[cfg(unix)]
    if is_public {
        // As for any new file; the user's umask applies.
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    builder.tempfile_in(folder)
}

/// Another program has the old file open, or it belongs to somebody else. It
/// is written in place, while the complete copy still exists.
fn overwrite(new: TempPath, target: &Path) -> io::Result<()> {
    let copy = || {
        let mut file = OpenOptions::new().write(true).truncate(true).open(target)?;
        io::copy(&mut File::open(&new)?, &mut file)?;
        file.sync_all()
    };
    let Err(error) = copy() else {
        return Ok(());
    };
    let kept: PathBuf = new.keep().map_err(|failed| failed.error)?;
    let message = format!("{error}. The complete text is in {}", kept.display());
    Err(io::Error::new(error.kind(), message))
}

/// Whether hard links lead to the file. They would go on leading to the old
/// one.
#[cfg(unix)]
fn has_other_names(_file: &File, meta: &Metadata) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    Ok(meta.nlink() > 1)
}

#[cfg(windows)]
fn has_other_names(file: &File, _meta: &Metadata) -> io::Result<bool> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open as long as `file` is, and `info` is written
    // before the call returns.
    let done = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info.nNumberOfLinks > 1)
}

/// Give the new file the permissions of the old one. Returns false when the
/// old one has something that a new file cannot get.
#[cfg(unix)]
fn keep_attributes(new: &File, old: &Metadata) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let now = new.metadata()?;
    if (now.uid(), now.gid()) != (old.uid(), old.gid()) {
        return Ok(false);
    }
    new.set_permissions(old.permissions())?;
    Ok(true)
}

/// `swap` does it.
#[cfg(not(unix))]
fn keep_attributes(_new: &File, _old: &Metadata) -> io::Result<bool> {
    Ok(true)
}

#[cfg(not(windows))]
fn swap(new: &Path, old: &Path) -> io::Result<()> {
    fs::rename(new, old)
}

/// Unlike renaming, this keeps the access rights of the old file.
#[cfg(windows)]
fn swap(new: &Path, old: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null;
    use windows_sys::Win32::Storage::FileSystem::{
        ReplaceFileW, REPLACEFILE_IGNORE_ACL_ERRORS, REPLACEFILE_IGNORE_MERGE_ERRORS,
    };
    let wide = |path: &Path| -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() };
    let (new, old) = (wide(new), wide(old));
    let flags = REPLACEFILE_IGNORE_ACL_ERRORS | REPLACEFILE_IGNORE_MERGE_ERRORS;
    // SAFETY: both paths end with a zero and live until the call returns. The
    // other pointers may be null.
    let done = unsafe { ReplaceFileW(old.as_ptr(), new.as_ptr(), null(), flags, null(), null()) };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    fn folder() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn write(path: &Path, text: &str) -> Result<(), String> {
        replace_file(path, |file| file.write_all(text.as_bytes()))
    }

    fn files_in(folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn files_are_made_and_replaced() {
        let folder = folder();
        let path = folder.path().join("a.json");
        for text in ["first, and longer", "second"] {
            write(&path, text).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        assert_eq!(files_in(folder.path()), 1);
    }

    #[test]
    fn a_failure_halfway_leaves_the_old_file() {
        let folder = folder();
        let path = folder.path().join("a.json");
        fs::write(&path, "old").unwrap();
        let result = replace_file(&path, |file| {
            file.write_all(b"half of")?;
            Err(io::Error::other("the disk is full"))
        });
        assert_eq!(result.unwrap_err(), "the disk is full");
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        assert_eq!(files_in(folder.path()), 1);
    }

    #[test]
    fn the_old_file_is_there_while_the_new_one_is_written() {
        let folder = folder();
        let path = folder.path().join("a.json");
        fs::write(&path, "old").unwrap();
        replace_file(&path, |file| {
            file.write_all(b"new")?;
            assert_eq!(fs::read_to_string(&path)?, "old");
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    }

    /// Whoever has the old file open goes on reading it, so there was never a
    /// half-written one.
    #[test]
    fn the_new_file_takes_the_place_of_the_old_one() {
        use std::io::Read as _;
        let folder = folder();
        let path = folder.path().join("a.json");
        fs::write(&path, "old").unwrap();
        let mut open = File::open(&path).unwrap();
        write(&path, "new").unwrap();
        let mut text = String::new();
        open.read_to_string(&mut text).unwrap();
        assert_eq!(text, "old");
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn hard_links_lead_to_the_new_text() {
        let folder = folder();
        let (path, other) = (folder.path().join("a.json"), folder.path().join("b.json"));
        fs::write(&path, "old and longer").unwrap();
        fs::hard_link(&path, &other).unwrap();
        write(&path, "new").unwrap();
        for path in [&path, &other] {
            assert_eq!(fs::read_to_string(path).unwrap(), "new");
        }
        assert_eq!(files_in(folder.path()), 2);
    }

    #[test]
    fn a_read_only_file_is_refused() {
        let folder = folder();
        let path = folder.path().join("a.json");
        fs::write(&path, "old").unwrap();
        let set_read_only = |on: bool| {
            let mut permissions = fs::metadata(&path).unwrap().permissions();
            permissions.set_readonly(on);
            fs::set_permissions(&path, permissions).unwrap();
        };
        set_read_only(true);
        // An administrator may write it all the same.
        if OpenOptions::new().write(true).open(&path).is_err() {
            assert!(write(&path, "new").is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        }
        #[allow(clippy::permissions_set_readonly_false)]
        set_read_only(false);
    }

    /// An editor or a virus scanner may have the file open, in a way that
    /// lets others write it but not replace it.
    #[cfg(windows)]
    #[test]
    fn a_file_that_is_in_use_is_written_in_place() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = folder();
        let path = folder.path().join("a.json");
        fs::write(&path, "old and longer").unwrap();
        let read_and_write = 3;
        let in_use = OpenOptions::new()
            .read(true)
            .share_mode(read_and_write)
            .open(&path)
            .unwrap();
        write(&path, "new").unwrap();
        drop(in_use);
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(files_in(folder.path()), 1);
    }

    #[cfg(unix)]
    #[test]
    fn links_and_permissions_survive() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let folder = folder();
        let (path, link) = (folder.path().join("a.json"), folder.path().join("link"));
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        symlink(&path, &link).unwrap();
        write(&link, "new").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_in_a_closed_folder_is_written_in_place() {
        use std::os::unix::fs::PermissionsExt;
        let folder = folder();
        let path = folder.path().join("a.json");
        fs::write(&path, "old and longer").unwrap();
        let set_mode = |mode| {
            fs::set_permissions(folder.path(), fs::Permissions::from_mode(mode)).unwrap();
        };
        set_mode(0o555);
        let result = write(&path, "new");
        set_mode(0o755);
        result.unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    }
}
