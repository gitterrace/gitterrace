//! The working tree view kept between requests while file events watch the tree.
//!
//! A scan costs tens of milliseconds on a large tree, and every blob, blame and commit page whose
//! basket names a file asks for one. The view is reused only while a tree watcher runs and has
//! not degraded: without events nothing says the disk moved. The key also holds what moves
//! before the debounced nudge arrives: the index (`git add`, `git reset`), HEAD and the file
//! limit. An edit is seen once its nudge lands, the moment the page itself refreshes.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use crate::worktree::WorktreeView;
use crate::{Repo, Result};

/// What a cached view was scanned under. Any field moving means scan again.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    generation: u64,
    /// Modification time in nanoseconds and size of the index file.
    index: Option<(u128, u64)>,
    head: Option<String>,
    files: usize,
}

#[derive(Default)]
struct Events {
    /// Moves on every nudge of a tree watcher and when one stops.
    generation: AtomicU64,
    watchers: AtomicUsize,
    /// A watcher lost watches: events may be missed from now on, so nothing is cached.
    degraded: AtomicBool,
}

/// One view per repository handle, see the module docs.
#[derive(Default)]
pub(crate) struct ViewCache {
    events: Arc<Events>,
    last: Mutex<Option<(Key, Arc<WorktreeView>)>>,
}

/// Held by a running tree watcher: while one is alive the cache may answer.
pub(crate) struct Lease(Arc<Events>);

impl ViewCache {
    /// Marks a tree watcher as running until the lease drops.
    pub(crate) fn lease(&self) -> Lease {
        self.events.watchers.fetch_add(1, Ordering::SeqCst);
        Lease(Arc::clone(&self.events))
    }

    pub(crate) fn clear(&self) {
        if let Ok(mut last) = self.last.lock() {
            *last = None;
        }
    }

    /// The view for the tree as it is now: the kept one when nothing moved, else a new scan.
    pub(crate) fn view(&self, repo: &Repo) -> Result<Arc<WorktreeView>> {
        if !self.trusted() {
            self.clear();
            return WorktreeView::open(repo).map(Arc::new);
        }
        // Read before the scan: an event during it moves the generation past this key, so the
        // next read scans again instead of keeping a view that may have missed it.
        let key = Key {
            generation: self.events.generation.load(Ordering::SeqCst),
            index: index_stamp(repo),
            head: repo.resolve("HEAD").ok(),
            files: repo.worktree_files(),
        };
        if let Ok(last) = self.last.lock()
            && let Some((k, v)) = last.as_ref()
            && *k == key
        {
            return Ok(Arc::clone(v));
        }
        let view = Arc::new(WorktreeView::open(repo)?);
        if let Ok(mut last) = self.last.lock() {
            *last = Some((key, Arc::clone(&view)));
        }
        Ok(view)
    }

    fn trusted(&self) -> bool {
        self.events.watchers.load(Ordering::SeqCst) > 0
            && !self.events.degraded.load(Ordering::SeqCst)
    }
}

impl Lease {
    /// What the watcher calls on each nudge, before anyone looks again: `degraded` when it
    /// lost watches. Owns the lease, so the cache stops answering when the watcher's callback
    /// is dropped (its thread ended or it never started).
    pub(crate) fn into_bumper(self) -> impl Fn(bool) + Send + 'static {
        move |degraded| {
            if degraded {
                self.0.degraded.store(true, Ordering::SeqCst);
            }
            self.0.generation.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.0.watchers.fetch_sub(1, Ordering::SeqCst);
        self.0.generation.fetch_add(1, Ordering::SeqCst);
    }
}

fn index_stamp(repo: &Repo) -> Option<(u128, u64)> {
    let m = std::fs::metadata(repo.git_dir().join("index")).ok()?;
    let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    Some((t, m.len()))
}

#[cfg(test)]
mod tests {
    use gitterrace_testkit::{Fixture, git};

    use crate::Repo;
    use crate::worktree::{WtFile, scans};

    fn repo() -> (tempfile::TempDir, Repo) {
        let dir = tempfile::tempdir().expect("tempdir");
        let _init =
            Fixture::init(dir.path()).write("a.txt", "1\n").write("b.txt", "2\n").commit("init");
        let repo = Repo::discover(dir.path()).expect("repo");
        (dir, repo)
    }

    fn read(repo: &Repo) -> std::sync::Arc<super::WorktreeView> {
        repo.view_cache.view(repo).expect("view")
    }

    /// Guards the cost (a scan per page read) and the staleness the cache could add: an
    /// index written by `git add` before its nudge arrives must not answer from the old view.
    #[test]
    fn a_watched_tree_is_scanned_once_per_change_and_again_when_the_index_moves() {
        let (d, repo) = repo();
        let nudge = repo.view_cache.lease().into_bumper();
        let before = scans::count();
        read(&repo);
        read(&repo);
        assert_eq!(scans::count(), before + 1, "two reads with no change scanned twice");

        std::fs::write(d.path().join("a.txt"), "edited\n").expect("write");
        nudge(false);
        let v = read(&repo);
        read(&repo);
        assert_eq!(scans::count(), before + 2, "a nudge must scan once, then keep the view");
        assert!(matches!(v.file("a.txt", 1 << 20), WtFile::Data(_)), "the edit is not seen");

        std::fs::write(d.path().join("b.txt"), "staged\n").expect("write");
        git(d.path(), &["add", "b.txt"]);
        let v = read(&repo);
        assert_eq!(scans::count(), before + 3, "a new index answered from the old view");
        assert!(v.changed.contains("b.txt"), "the staged file is missing after git add");
    }

    #[test]
    fn without_a_live_watcher_every_read_scans() {
        let (_d, repo) = repo();
        let before = scans::count();
        read(&repo);
        read(&repo);
        assert_eq!(scans::count(), before + 2, "no watcher: nothing says the tree moved");

        let nudge = repo.view_cache.lease().into_bumper();
        read(&repo);
        nudge(true);
        read(&repo);
        read(&repo);
        assert_eq!(scans::count(), before + 5, "a degraded watcher may miss events");

        let (_d, repo) = self::repo();
        let lease = repo.view_cache.lease();
        let before = scans::count();
        read(&repo);
        drop(lease);
        read(&repo);
        read(&repo);
        assert_eq!(scans::count(), before + 3, "a stopped watcher kept the cache alive");
    }
}
