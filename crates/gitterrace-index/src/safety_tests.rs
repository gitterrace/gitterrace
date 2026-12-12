//! Guards for what the store promises its users when writers meet: a whole set is never
//! thrown away by a stale failure.

use std::io;
use std::path::Path;

use crate::Index;
use crate::tests::Paths;

fn built() -> io::Result<(tempfile::TempDir, Index, Paths)> {
    let dir = tempfile::tempdir()?;
    let idx = Index::open_dir(dir.path().join("gitterrace"))?;
    let src = Paths::new("a", 3);
    idx.update(&src, "HEAD", &|_| {})?;
    Ok((dir, idx, src))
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
