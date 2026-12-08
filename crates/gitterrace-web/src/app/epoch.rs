//! A `.git` made again under a running server: the repository handle, the API's handle and the
//! cache move to the new one before any read reaches the old.
//!
//! `rm -rf .git && git init`, or a fresh clone moved into place, leaves the server holding the
//! old object store and a cache of the old history. Its reads would then fail ("object not
//! found") or show the old repository. The epoch ([`gitterrace_git::Parts::epoch`]) is the git
//! directory's identity, two `stat` calls, so every request checks it and the refresher reacts
//! to it as a change kind. Whoever sees it move first reopens; the rest wait for that and read
//! the new repository. Errors while the `.git` is half made (gone, or not yet a repository)
//! stay the settle layer's 503.

use crate::app::App;
use crate::error::Result;

impl App {
    /// Whether this app or its API reads a `.git` other than the one at its path now.
    pub(crate) fn epoch_moved(&self) -> bool {
        self.repo.is_stale() || self.api().is_some_and(gitterrace_api::ApiState::is_stale)
    }

    /// Reopens the repository and the API on the `.git` at the path now and rebuilds the
    /// cache, when the epoch moved. True when this call reopened. Blocking: two `stat` calls
    /// when nothing moved, a reopen and a cache wipe when it did.
    ///
    /// One caller reopens at a time; a caller that waited finds the handle current and returns.
    /// The epoch is checked again under the lock, so a burst of requests reopens once.
    pub(crate) fn follow_epoch(&self) -> Result<bool> {
        if !self.epoch_moved() {
            return Ok(false);
        }
        let _one = match self.reopening.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if !self.epoch_moved() {
            return Ok(false);
        }
        tracing::info!("{}: .git was made again, reopening", self.name);
        // A `.git` still being made fails here: the caller answers 503 and the next request
        // tries again, since the handle keeps its old epoch.
        self.repo.reopen()?;
        if let Some(api) = self.api() {
            api.reopen();
        }
        // The cache folder lives in the old `.git` (gone) or holds the old history: either way
        // a rebuild, which also drops every source, table and page memo over it.
        self.unreadable_now()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gitterrace_testkit::{Fixture, get, wait};

    /// The guard of the class "a read reaches a stale repository handle after `.git` was made
    /// again": a re-init under a running app, then the first request after it answers 200 with
    /// the new repository, never a 503 of the settle layer and never the old history. Red
    /// without the epoch check: that first answer was a 503 (a read of the old
    /// object store failed) or a page of the old commits. Second catch: a `.git` replaced by a
    /// fresh clone moved into place (`rm -rf .git && git clone`), whose inode differs while
    /// HEAD and the refs may stat the same.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_first_request_after_a_git_dir_made_again_reads_the_new_repository() {
        let tmp = tempfile::tempdir().expect("tmp");
        let p = Fixture::init(&tmp.path().join("r"))
            .write("old.txt", "old\n")
            .commit("feat: old history")
            .path()
            .to_owned();
        let router = crate::wiring_tests::router(&p, crate::wiring_tests::with(|_| {}));
        let prefix = gitterrace_testkit::base(&router).await;
        gitterrace_testkit::oracle::ready(&router).await;
        let (s, body) = get(&router, &format!("{prefix}/log/HEAD")).await;
        assert_eq!(s, 200);
        assert!(body.contains("old history"), "the old history is served first");

        let git = p.join(".git");
        let drop_git = || {
            wait::until_blocking("drop .git", || {
                std::fs::remove_dir_all(&git).is_ok() || !git.exists()
            });
        };
        drop_git();
        let again = Fixture::init(&p).write("new.txt", "new\n").commit("feat: new history");
        assert_eq!(again.path(), p, "the same folder, a new history");
        first_reads_are_new(&router, &prefix, "new history", "old history").await;

        let other = tmp.path().join("clone");
        let cloned = Fixture::init(&other).write("c.txt", "c\n").commit("feat: cloned history");
        assert_eq!(cloned.path(), other);
        drop_git();
        std::fs::rename(other.join(".git"), &git).expect("move the clone in");
        first_reads_are_new(&router, &prefix, "cloned history", "new history").await;
    }

    /// The first answers after the swap: the log and the API name `new` and never `old`, and
    /// the insights pages answer 200 (the indexing page while the cache rebuilds), until they
    /// show `new` too. No answer on the way is a 503 or a 500.
    async fn first_reads_are_new(router: &axum::Router, prefix: &str, new: &str, old: &str) {
        let (s, body) = get(router, &format!("{prefix}/log/HEAD")).await;
        assert_eq!(s, 200, "the first request after the swap: {body}");
        assert!(body.contains(new) && !body.contains(old), "the log reads the new .git");
        let (s, body) = get(router, &format!("{prefix}/api/v1/log")).await;
        assert_eq!(s, 200, "the API after the swap: {body}");
        assert!(body.contains(new) && !body.contains(old), "the API reads the new .git");
        let r = Arc::new(router.clone());
        let u = format!("{prefix}/stats/contributors");
        // The last answer is kept so a timeout says what the page still waited for: the
        // indexing notice, or the repo id that was never computed for the new `.git`.
        let last = Arc::new(std::sync::Mutex::new(String::new()));
        let ok = wait::within(wait::deadline(), || {
            let (r, u, last) = (Arc::clone(&r), u.clone(), Arc::clone(&last));
            async move {
                let (s, body) = get(&r, &u).await;
                assert_eq!(s, 200, "{u} while the cache rebuilds: {body}");
                let done = wait::indexed(&body);
                if let Ok(mut l) = last.lock() {
                    *l = format!(
                        "indexing notice: {}, repo id unknown: {}, state: {:?}",
                        body.contains("data-progress"),
                        !wait::identified(&body),
                        body.find("class=\"badge")
                            .map(|i| body[i..].chars().take(160).collect::<String>()),
                    );
                }
                done
            }
        })
        .await;
        let seen = last.lock().map(|l| l.clone()).unwrap_or_default();
        assert!(ok, "insights of the new history not within {:?}: {seen}", wait::deadline());
        let (_, body) = get(router, &format!("{prefix}/api/v1/repo")).await;
        assert!(body.contains("\"commits\":1"), "the API counts the new history: {body}");
    }
}
