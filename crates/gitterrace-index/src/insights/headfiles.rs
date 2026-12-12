use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;

use gitterrace_git::{BlobReader, MAX_TEXT_BYTES, Repo};

pub(crate) const CACHE_FILE: &str = "lines.json";

/// Most blobs the file keeps. A blob id and its count take under 64 bytes of JSON, so this stays
/// far below the read bound (`cache::MAX_READ`): a file past that bound would read as empty and
/// every count be read from git again, forever. Not configurable: a bound on a derived file.
pub(crate) const MAX_ENTRIES: usize = 500_000;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct HeadFile {
    pub path: String,
    pub lines: u32,
}

/// Line counts per blob id, kept in `.git/gitterrace/lines.json`. A blob never changes, so the
/// cache never goes stale; losing it only costs a re-read.
#[derive(Debug, Default)]
pub struct LineCache {
    pub(crate) map: HashMap<String, u32>,
    pub(crate) dirty: bool,
    /// Blobs this run looked up: what a save keeps once the map is over [`MAX_ENTRIES`].
    pub(crate) seen: HashSet<String>,
}

impl LineCache {
    pub fn load(dir: &Path) -> Self {
        let map = crate::cache::read(dir, CACHE_FILE)
            .ok()
            .flatten()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self { map, dirty: false, seen: HashSet::new() }
    }

    pub fn save(&mut self, dir: &Path) -> io::Result<()> {
        if !self.dirty {
            return Ok(());
        }
        if self.map.len() > MAX_ENTRIES {
            // Blobs this run did not ask for go first; each is only a re-read away.
            let seen = std::mem::take(&mut self.seen);
            self.map.retain(|k, _| seen.contains(k));
            if self.map.len() > MAX_ENTRIES {
                self.map.clear();
            }
        }
        let bytes = serde_json::to_vec(&self.map).map_err(io::Error::other)?;
        crate::cache::write_atomic(dir, CACHE_FILE, &bytes)?;
        self.dirty = false;
        Ok(())
    }
}

/// Text files of the tree at `rev` with line counts. Binary and oversized blobs are left out.
/// Missing counts are read once and remembered in `cache`.
pub fn head_files(
    repo: &Repo,
    rev: &str,
    cache: &mut LineCache,
) -> gitterrace_git::Result<Vec<HeadFile>> {
    let reader = BlobReader::open(repo)?;
    let mut out = Vec::new();
    for f in gitterrace_git::files(repo, rev)? {
        let key = f.blob.hex();
        cache.seen.insert(key.clone());
        let lines = if let Some(n) = cache.map.get(&key) {
            *n
        } else {
            // Binary or oversized blobs are cached as 0 so they are not re-read.
            let n = reader.line_count(f.blob, MAX_TEXT_BYTES).unwrap_or(0);
            cache.map.insert(key, n);
            cache.dirty = true;
            n
        };
        if lines > 0 {
            out.push(HeadFile { path: f.path, lines });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::LineCache;

    #[test]
    fn cache_round_trips() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = LineCache::default();
        c.map.insert("abc".into(), 7);
        c.dirty = true;
        c.save(dir.path())?;
        assert_eq!(LineCache::load(dir.path()).map.len(), 1);
        Ok(())
    }

    /// Red when the file grows without bound: blobs of every tree ever asked for stay, until the
    /// file passes the read bound and reads as empty.
    #[test]
    fn saving_a_map_past_the_bound_leaves_a_file_that_loads_within_it() -> std::io::Result<()> {
        const BOUND: usize = 500_000;
        let dir = tempfile::tempdir()?;
        let mut c = LineCache::default();
        for i in 0..=BOUND {
            c.map.insert(format!("{i:040x}"), 7);
        }
        c.dirty = true;
        c.save(dir.path())?;
        assert!(LineCache::load(dir.path()).map.len() <= BOUND);
        Ok(())
    }

    /// What a save keeps once over the bound: the blobs this run looked up.
    #[test]
    fn a_save_over_the_bound_keeps_the_blobs_in_use() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = LineCache::default();
        for i in 0..=super::MAX_ENTRIES {
            c.map.insert(format!("{i:040x}"), 7);
        }
        c.seen.insert(format!("{:040x}", 3));
        c.dirty = true;
        c.save(dir.path())?;
        assert_eq!(LineCache::load(dir.path()).map.len(), 1);
        Ok(())
    }

    /// The bound leaves room under the read bound for a line that is 70 bytes wide.
    #[test]
    fn a_full_file_stays_under_the_read_bound() {
        assert!(super::MAX_ENTRIES as u64 * 70 <= crate::cache::MAX_READ);
    }
}
