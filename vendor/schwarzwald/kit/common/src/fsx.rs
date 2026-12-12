//! Saving a file so a reader never sees half of it: write a temp file in the same folder, then
//! rename it over the name.
//!
//! [`replace_file`] is the swap alone, for a caller that wrote its own temp file. [`write_atomic`]
//! does the whole save: a fresh temp file opened without following links, the bytes, an fsync,
//! the swap, then an fsync of the folder so the rename survives a power cut.
//!
//! A folder can come from outside, for example an unpacked archive, so a symlink at the name or
//! at the folder is refused rather than written through.
//!
//! On Windows a plain rename fails with access denied when any reader still holds the
//! destination open, even one closing it that moment. `ReplaceFileW` swaps while the destination
//! is open, so [`replace_file`] uses it whenever the destination exists.

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Move `from` onto `to` in one step, replacing `to` if it exists.
///
/// On failure `from` stays in place for the caller to remove, and `to` keeps its old contents.
///
/// # Errors
///
/// The operating system's error for the rename or replace.
pub fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    if to.exists() {
        return windows::replace(from, to);
    }
    fs::rename(from, to)
}

/// Replace `dir/name` with `bytes`, with `mode` on unix.
///
/// The temp file is `.{name}.{pid}.{n}.tmp`, unique to this call, created new. A failed save
/// removes it and leaves the old file whole.
///
/// # Errors
///
/// When `dir` is not a real folder, `name` exists and is not a regular file, or a step fails.
pub fn write_atomic(dir: &Path, name: &str, bytes: &[u8], mode: u32) -> io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let path = regular_entry(dir, name)?;
    let tmp = dir.join(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    set_mode(&mut o, mode);
    let saved = no_follow(&mut o)
        .open(&tmp)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| replace_file(&tmp, &path));
    if saved.is_err() {
        // Best effort: the temp name belongs to this call alone.
        drop(fs::remove_file(&tmp));
    }
    saved?;
    sync_dir(dir)
}

/// Make a rename in `dir` durable. Windows has no folder handle to sync and NTFS journals renames.
///
/// # Errors
///
/// When the folder cannot be opened or synced.
fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        fs::File::open(dir)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}

/// `dir/name`, once `dir` is a real folder and `name`, when present, a regular file.
fn regular_entry(dir: &Path, name: &str) -> io::Result<PathBuf> {
    let refused = |p: &Path| {
        io::Error::other(format!(
            "refusing {}: not a regular file or folder",
            p.display()
        ))
    };
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(refused(dir));
    }
    let path = dir.join(name);
    match fs::symlink_metadata(&path) {
        Ok(m) if !m.is_file() => Err(refused(&path)),
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(path),
    }
}

#[cfg(unix)]
fn no_follow(o: &mut OpenOptions) -> &mut OpenOptions {
    use std::os::unix::fs::OpenOptionsExt as _;
    o.custom_flags(libc::O_NOFOLLOW)
}

#[cfg(not(unix))]
fn no_follow(o: &mut OpenOptions) -> &mut OpenOptions {
    o
}

#[cfg(unix)]
fn set_mode(o: &mut OpenOptions, mode: u32) {
    use std::os::unix::fs::OpenOptionsExt as _;
    o.mode(mode);
}

#[cfg(not(unix))]
fn set_mode(_: &mut OpenOptions, _: u32) {}

#[cfg(windows)]
#[expect(unsafe_code, reason = "ReplaceFileW is a Win32 call")]
mod windows {
    use std::io;
    use std::os::windows::ffi::OsStrExt as _;
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::{REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW};

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub(super) fn replace(from: &Path, to: &Path) -> io::Result<()> {
        let (replaced, replacement) = (wide(to), wide(from));
        // IGNORE_MERGE_ERRORS: the swap still happens when optional metadata cannot be merged.
        // SAFETY: both buffers are NUL-terminated UTF-16 that outlive the call, the rest are null.
        let ok = unsafe {
            ReplaceFileW(
                replaced.as_ptr(),
                replacement.as_ptr(),
                std::ptr::null(),
                REPLACEFILE_IGNORE_MERGE_ERRORS,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::fsx::{replace_file, write_atomic};

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("temp dir")
    }

    #[test]
    fn replace_file_swaps_over_an_existing_file_and_consumes_the_source() {
        let t = dir();
        let (dest, tmp) = (t.path().join("f.toml"), t.path().join("f.toml.tmp"));
        fs::write(&dest, "old").expect("seed");
        fs::write(&tmp, "new").expect("seed");
        replace_file(&tmp, &dest).expect("replace");
        assert_eq!(fs::read_to_string(&dest).expect("read"), "new");
        assert!(!tmp.exists());
    }

    #[test]
    fn replace_file_creates_a_missing_destination() {
        let t = dir();
        let (dest, tmp) = (t.path().join("f"), t.path().join("f.tmp"));
        fs::write(&tmp, "new").expect("seed");
        replace_file(&tmp, &dest).expect("create");
        assert_eq!(fs::read_to_string(&dest).expect("read"), "new");
    }

    #[test]
    fn a_missing_source_is_an_error_and_the_destination_keeps_its_contents() {
        let t = dir();
        let dest = t.path().join("f");
        fs::write(&dest, "old").expect("seed");
        assert!(replace_file(&t.path().join("absent"), &dest).is_err());
        assert_eq!(fs::read_to_string(&dest).expect("read"), "old");
    }

    #[test]
    fn write_atomic_writes_replaces_reads_back_and_leaves_no_temp_file() {
        let t = dir();
        write_atomic(t.path(), "f", b"one", 0o644).expect("write");
        write_atomic(t.path(), "f", b"two", 0o644).expect("replace");
        assert_eq!(fs::read(t.path().join("f")).expect("read"), b"two");
        let names: Vec<_> = fs::read_dir(t.path())
            .expect("list")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(names, ["f"]);
    }

    #[cfg(unix)]
    #[test]
    fn write_atomic_sets_the_mode() {
        use std::os::unix::fs::PermissionsExt as _;
        let t = dir();
        write_atomic(t.path(), "secret", b"x", 0o600).expect("write");
        let mode = fs::metadata(t.path().join("secret"))
            .expect("stat")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_folder_at_the_name_is_refused() {
        let t = dir();
        fs::create_dir(t.path().join("f")).expect("mkdir");
        assert!(write_atomic(t.path(), "f", b"x", 0o644).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_the_file_or_the_folder_is_refused_and_its_target_kept() {
        use std::os::unix::fs::symlink;
        let t = dir();
        let victim = t.path().join("victim");
        fs::write(&victim, "keep").expect("seed");
        let d = t.path().join("d");
        fs::create_dir(&d).expect("mkdir");
        symlink(&victim, d.join("f")).expect("link");
        assert!(write_atomic(&d, "f", b"x", 0o644).is_err());
        let linked = t.path().join("linked");
        symlink(&d, &linked).expect("link dir");
        assert!(write_atomic(&linked, "g", b"x", 0o644).is_err());
        assert!(!d.join("g").exists());
        assert_eq!(fs::read_to_string(&victim).expect("read"), "keep");
    }
}
