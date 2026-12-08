//! Tests of the sessions sidecar. Transcripts are fixtures in a temp folder.

use std::io;
use std::path::{Path, PathBuf};

use gitterrace_agents::{Budget, Found, Limits, encode_cwd, find, touches};
use gitterrace_testkit::transcripts::{SESSION, Transcripts, edit, user};

use super::{FILE, MAGIC, decode};
use crate::Index;

const CWD: &str = "/w/repo";
const OTHER: &str = "11111111-2222-3333-4444-555555555555";

fn open() -> io::Result<(tempfile::TempDir, Index)> {
    let tmp = tempfile::tempdir()?;
    let idx = Index::open_dir(tmp.path().join("gitterrace"))?;
    Ok((tmp, idx))
}

fn scan(t: &Transcripts) -> Found {
    find(&[t.root().to_path_buf()], &[PathBuf::from(CWD)], &Budget::default())
}

fn write(t: &Transcripts, session: &str, prompt: &str) -> PathBuf {
    let lines = [
        user(session, CWD, "main", "2026-11-19T23:35:07.795Z", prompt),
        edit(
            session,
            CWD,
            "main",
            "2026-11-19T23:36:07.795Z",
            "/w/repo/a.rs",
            "let value = 12_345;",
        ),
    ];
    t.write(&encode_cwd(Path::new(CWD)), session, &lines)
}

/// Gives `idx` a sidecar, for the test that lists every file a cache folder holds.
pub(crate) fn seed(idx: &Index) {
    let t = Transcripts::new();
    write(&t, SESSION, "seed");
    idx.sessions_refresh(&scan(&t), &Limits::default());
}

#[test]
fn a_refresh_reads_each_file_once_and_then_serves_the_sidecar() -> io::Result<()> {
    let (_tmp, idx) = open()?;
    let t = Transcripts::new();
    write(&t, SESSION, "first");
    let set = idx.sessions_refresh(&scan(&t), &Limits::default());
    assert_eq!((set.sessions.len(), set.read), (1, 1));
    assert_eq!(set.sessions[0].first_prompt, "first");

    let again = idx.sessions_refresh(&scan(&t), &Limits::default());
    assert_eq!((again.sessions.len(), again.read), (1, 0), "an unchanged file is not read");
    Ok(())
}

#[test]
fn the_sidecar_survives_a_new_process_and_reads_only_what_changed() -> io::Result<()> {
    let (tmp, idx) = open()?;
    let t = Transcripts::new();
    write(&t, SESSION, "first");
    idx.sessions_refresh(&scan(&t), &Limits::default());
    idx.sessions_clear()?; // forgets the in-process memo and the file
    idx.sessions_refresh(&scan(&t), &Limits::default());
    // A second handle on the same folder has the file but not this process's memo.
    let fresh = Index::open_dir(tmp.path().join("gitterrace"))?;
    super::memo().lock().map_err(|_| io::Error::other("poisoned"))?.clear();
    write(&t, OTHER, "second");
    let set = fresh.sessions_refresh(&scan(&t), &Limits::default());
    assert_eq!((set.sessions.len(), set.read), (2, 1), "only the new file is read");
    Ok(())
}

#[test]
fn a_rewritten_file_is_read_again() -> io::Result<()> {
    let (_tmp, idx) = open()?;
    let t = Transcripts::new();
    write(&t, SESSION, "short");
    idx.sessions_refresh(&scan(&t), &Limits::default());
    write(&t, SESSION, "a much longer first prompt than before");
    let set = idx.sessions_refresh(&scan(&t), &Limits::default());
    assert_eq!(
        (set.read, set.sessions[0].first_prompt.as_str()),
        (1, "a much longer first prompt than before")
    );
    Ok(())
}

#[test]
fn the_sidecar_is_checksummed_and_a_damaged_one_is_rebuilt() -> io::Result<()> {
    let (_tmp, idx) = open()?;
    let t = Transcripts::new();
    write(&t, SESSION, "first");
    idx.sessions_refresh(&scan(&t), &Limits::default());
    let path = idx.dir().join(FILE);
    let bytes = std::fs::read(&path)?;
    assert!(bytes.starts_with(MAGIC.as_bytes()));
    assert!(decode(&bytes).is_some());
    let mut bad = bytes.clone();
    let last = bad.len() - 3;
    bad[last] ^= 0x20;
    assert!(decode(&bad).is_none(), "a flipped byte fails the checksum");
    assert!(decode(&bytes[..bytes.len() - 5]).is_none(), "a cut file fails the length");
    assert!(decode(b"garbage").is_none());
    std::fs::write(&path, &bad)?;
    super::memo().lock().map_err(|_| io::Error::other("poisoned"))?.clear();
    let set = idx.sessions_refresh(&scan(&t), &Limits::default());
    assert_eq!((set.sessions.len(), set.read), (1, 1), "rebuilt from the transcripts");
    Ok(())
}

#[cfg(unix)]
#[test]
fn the_sidecar_is_owner_only() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let (_tmp, idx) = open()?;
    let t = Transcripts::new();
    write(&t, SESSION, "first");
    idx.sessions_refresh(&scan(&t), &Limits::default());
    let mode = std::fs::metadata(idx.dir().join(FILE))?.permissions().mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
    Ok(())
}

#[test]
fn clearing_removes_the_file_and_the_memo() -> io::Result<()> {
    let (_tmp, idx) = open()?;
    let t = Transcripts::new();
    write(&t, SESSION, "first");
    idx.sessions_refresh(&scan(&t), &Limits::default());
    assert!(idx.dir().join(FILE).exists());
    idx.sessions_clear()?;
    assert!(!idx.dir().join(FILE).exists());
    idx.sessions_clear()?; // already gone is fine
    Ok(())
}

/// The index never goes looking for transcripts on its own: opening it, building it and
/// writing its other files touch no transcript root.
#[test]
fn building_the_index_touches_no_transcript_root() -> io::Result<()> {
    let t = Transcripts::new();
    write(&t, SESSION, "first");
    let (_tmp, idx) = open()?;
    idx.viewed_set(&[("a".to_owned(), "h".to_owned())], true, 1)?;
    assert_eq!(touches(t.root()), 0);
    Ok(())
}
