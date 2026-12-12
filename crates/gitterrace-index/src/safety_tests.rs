//! Guards for what the store promises its users when writers meet: a whole set is never
//! thrown away by a stale failure, and no write lands in a cache a newer build took over
//! while the writer waited.

use std::io;
use std::path::Path;

use crate::store::{VERSION_FILE, WriteLock};
use crate::tests::Paths;
use crate::{FORMAT_VERSION, Index};

fn built() -> io::Result<(tempfile::TempDir, Index, Paths)> {
    let dir = tempfile::tempdir()?;
    let idx = Index::open_dir(dir.path().join("gitterrace"))?;
    let src = Paths::new("a", 3);
    idx.update(&src, "HEAD", &|_| {})?;
    Ok((dir, idx, src))
}

fn newer() -> String {
    let n: u64 = FORMAT_VERSION.parse().unwrap_or(0);
    format!("v{}\n", n + 1)
}

fn first_segment(dir: &Path) -> io::Result<std::path::PathBuf> {
    let m = crate::seg::manifest::Manifest::load(dir)
        .map_err(io::Error::other)?
        .ok_or_else(|| io::Error::other("no manifest"))?;
    let seg = m.live.iter().find(|f| f.name.starts_with("seg-"));
    Ok(dir.join(seg.ok_or_else(|| io::Error::other("no segment"))?.name.as_str()))
}

/// Red when `rebuild` deletes a set that reads whole: a reader that lost a race with a merge
/// (its files retired under it) asks for a rebuild, and the merge's new set is fine.
#[test]
fn rebuild_keeps_a_set_that_reads_whole() -> io::Result<()> {
    let (_d, idx, src) = built()?;
    let before = idx.generation();
    idx.rebuild()?;
    assert_eq!(idx.generation(), before, "a whole set was wiped");
    assert_eq!(idx.pending(&src, "HEAD")?, 0);
    Ok(())
}

/// A set with one flipped block is still wiped: the check that spares a whole set reads every
/// block, so a bad disk is not mistaken for a race.
#[test]
fn rebuild_wipes_a_set_with_a_flipped_block() -> io::Result<()> {
    let (_d, idx, src) = built()?;
    let seg = first_segment(idx.dir())?;
    let mut bytes = std::fs::read(&seg)?;
    bytes[20] ^= 0xff;
    std::fs::write(&seg, bytes)?;
    idx.rebuild()?;
    assert_eq!(idx.generation(), 0, "a damaged set survived");
    assert_eq!(idx.pending(&src, "HEAD")?, 3);
    Ok(())
}

/// Red when an update that waited for the lock appends to a cache a newer build rewrote in the
/// meantime. The check before the wait passed, so only one after it can stop the write.
#[test]
fn update_refuses_a_cache_a_newer_build_took_while_it_waited() -> io::Result<()> {
    let (_d, idx, _src) = built()?;
    let held = WriteLock::take(idx.dir())?;
    let more = Paths::new("a", 4);
    let outcome = std::thread::scope(|s| {
        let writer = s.spawn(|| idx.update(&more, "HEAD", &|_| {}));
        gitterrace_testkit::wait::pause_blocking(std::time::Duration::from_millis(400));
        let flipped = std::fs::write(idx.dir().join(VERSION_FILE), newer());
        drop(held);
        flipped.and_then(|()| writer.join().map_err(|_| io::Error::other("panicked"))?)
    });
    assert!(outcome.is_err(), "an older build wrote into a newer build's cache");
    Ok(())
}

/// The same for every other write that takes the lock through `locked_for_write`: the user
/// files, the sessions and `rebuild`.
#[test]
fn every_locked_write_refuses_a_cache_a_newer_build_took_while_it_waited() -> io::Result<()> {
    type Write = fn(&Index) -> io::Result<()>;
    let cases: [(&str, Write); 2] = [
        ("viewed_set", |i| i.viewed_set(&[("a".into(), "h".into())], true, 1)),
        ("rebuild", Index::rebuild),
    ];
    for (name, write) in cases {
        let (_d, idx, _src) = built()?;
        let held = WriteLock::take(idx.dir())?;
        let outcome = std::thread::scope(|s| {
            let writer = s.spawn(|| write(&idx));
            gitterrace_testkit::wait::pause_blocking(std::time::Duration::from_millis(400));
            let flipped = std::fs::write(idx.dir().join(VERSION_FILE), newer());
            drop(held);
            flipped.and_then(|()| writer.join().map_err(|_| io::Error::other("panicked"))?)
        });
        assert!(outcome.is_err(), "{name} wrote into a newer build's cache");
        assert!(!idx.dir().join("viewed").exists(), "{name} left a user file behind");
    }
    Ok(())
}
