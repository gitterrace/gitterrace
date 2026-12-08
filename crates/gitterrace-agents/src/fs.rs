//! Opening a transcript: never through a link, never a device or a pipe, and counted per root so
//! a test can prove a switched-off feature asked nothing of the disk.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

fn counters() -> &'static Mutex<HashMap<PathBuf, u64>> {
    static COUNTERS: OnceLock<Mutex<HashMap<PathBuf, u64>>> = OnceLock::new();
    COUNTERS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Records one request to the disk made on behalf of `root`.
pub(crate) fn note(root: &Path) {
    if let Ok(mut m) = counters().lock() {
        *m.entry(root.to_path_buf()).or_default() += 1;
    }
}

/// How many times this process listed or opened something under `root` (a configured root, as
/// handed to [`crate::find`]). Zero for a root nothing asked about.
pub fn touches(root: &Path) -> u64 {
    counters().lock().ok().and_then(|m| m.get(root).copied()).unwrap_or(0)
}

#[cfg(unix)]
fn no_follow(o: &mut OpenOptions) -> &mut OpenOptions {
    use std::os::unix::fs::OpenOptionsExt;
    // O_NONBLOCK so a FIFO opens at once and is then refused as not a regular file.
    o.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
}

#[cfg(windows)]
fn no_follow(o: &mut OpenOptions) -> &mut OpenOptions {
    use std::os::windows::fs::OpenOptionsExt;
    // FILE_FLAG_OPEN_REPARSE_POINT: a link opens as itself.
    o.custom_flags(0x0020_0000)
}

#[cfg(not(any(unix, windows)))]
fn no_follow(o: &mut OpenOptions) -> &mut OpenOptions {
    o
}

/// Opens `path` for reading on behalf of `root`. A link, and anything but a regular file, is
/// refused.
///
/// # Errors
/// When the open fails or the target is not a regular file.
pub fn open_regular(root: &Path, path: &Path) -> io::Result<File> {
    note(root);
    let mut o = OpenOptions::new();
    o.read(true);
    let f = no_follow(&mut o).open(path)?;
    if !f.metadata()?.is_file() {
        return Err(io::Error::other(format!("{} is not a regular file", path.display())));
    }
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::{open_regular, touches};

    #[test]
    fn a_link_and_a_folder_are_refused_and_every_open_is_counted() {
        let d = tempfile::tempdir().expect("tmp");
        let real = d.path().join("a.jsonl");
        std::fs::write(&real, "{}\n").expect("write");
        assert_eq!(touches(d.path()), 0);
        assert!(open_regular(d.path(), &real).is_ok());
        assert!(open_regular(d.path(), d.path()).is_err(), "a folder is not a transcript");
        #[cfg(unix)]
        {
            let link = d.path().join("l.jsonl");
            std::os::unix::fs::symlink(&real, &link).expect("symlink");
            assert!(open_regular(d.path(), &link).is_err(), "a link is not followed");
            assert_eq!(touches(d.path()), 3);
        }
    }
}
