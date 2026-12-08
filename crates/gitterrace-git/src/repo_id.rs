//! A repository's stable id: derived from its root commit, so it survives clones, renames and
//! moves, unlike the folder name. Permalinks carry it to find the served repo again.

use gitterrace_types::REPO_ID_LEN;

use crate::error::git;
use crate::{Repo, Result};

/// What the id cache holds for the handle open now.
enum Known {
    /// Not computed yet for this `.git`.
    No,
    /// Computed: `None` for a repository without commits.
    Yes(Option<String>),
}

impl Repo {
    /// The repo id: the first 12 hex of the oldest parentless commit reachable from HEAD.
    /// Several roots (a merged-in history) tie-break on the smaller id, so every clone agrees.
    /// `None` for a repository without commits. Computed once per opened `.git`: it walks
    /// history, and a [`Repo::reopen`] on a `.git` made again computes it anew.
    pub fn id(&self) -> Option<String> {
        if let Known::Yes(id) = self.id_now() {
            return id;
        }
        let _walk = self.id_walk.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Known::Yes(id) = self.id_now() {
            return id;
        }
        let epoch = self.opened_epoch();
        let id = self.root_id().ok().flatten();
        // A reopen during the walk moved the epoch: this id is of the old `.git`, so not kept.
        if self.opened_epoch() == epoch
            && let Ok(mut g) = self.id_cache.lock()
        {
            *g = Some((epoch, id.clone()));
        }
        id
    }

    /// [`Repo::id`] when it is already known, else `None` at once: never walks and never
    /// waits for a walk another thread is running. For a page, which must not stall behind it.
    pub fn id_if_known(&self) -> Option<String> {
        match self.id_now() {
            Known::Yes(id) => id,
            Known::No => None,
        }
    }

    /// The id kept for the handle open now, if it was computed for this `.git`.
    fn id_now(&self) -> Known {
        let Ok(g) = self.id_cache.lock() else {
            return Known::No;
        };
        match g.as_ref() {
            Some((epoch, id)) if *epoch == self.opened_epoch() => Known::Yes(id.clone()),
            _ => Known::No,
        }
    }

    fn root_id(&self) -> Result<Option<String>> {
        let repo = self.repo();
        let Ok(head) = repo.head_id() else {
            return Ok(None);
        };
        let mut best: Option<(i64, gix::ObjectId)> = None;
        let walk = repo
            .rev_walk([head.detach()])
            .with_commit_graph(crate::graph::commit_graph(&repo))
            .all()
            .map_err(git)?;
        for info in walk {
            let info = info.map_err(git)?;
            if !info.parent_ids.is_empty() {
                continue;
            }
            let time = info.object().map_err(git)?.time().map_err(git)?.seconds;
            let key = (time, info.id);
            if best.is_none_or(|b| key < b) {
                best = Some(key);
            }
        }
        Ok(best.map(|(_, id)| id.to_hex_with_len(REPO_ID_LEN).to_string()))
    }

    /// Whether `sha` names a commit here and, when given, `path` is a file or directory in it.
    /// Read from objects only, so `..` or an absolute path never matches. Goes through the
    /// resolver, so a committed-only handle never confirms a commit it would not show.
    pub fn has(&self, sha: &str, path: Option<&str>) -> bool {
        let repo = self.repo();
        if gix::ObjectId::from_hex(sha.as_bytes()).is_err() {
            return false;
        }
        let Ok(id) = self.resolve_id(&repo, sha) else {
            return false;
        };
        let Ok(commit) = repo.find_commit(id) else {
            return false;
        };
        let Some(path) = path.map(|p| p.trim_matches('/')).filter(|p| !p.is_empty()) else {
            return true;
        };
        if path.split('/').any(|c| c.is_empty() || c == "." || c == "..") {
            return false;
        }
        commit.tree().ok().and_then(|t| crate::treepath::lookup(&t, path).ok().flatten()).is_some()
    }
}

/// The served repo a permalink points at: its id matches and it holds the full `sha` (and
/// `path`). Two clones of one project share an id; the first that has the commit wins.
pub fn resolve_permalink<'a, R: AsRef<Repo>>(
    repos: &'a [R],
    id: &str,
    sha: &str,
    path: Option<&str>,
) -> Option<&'a R> {
    if sha.len() != 40 {
        return None;
    }
    repos.iter().find(|r| {
        let r = r.as_ref();
        r.id().as_deref() == Some(id) && r.has(sha, path)
    })
}

impl AsRef<Self> for Repo {
    fn as_ref(&self) -> &Self {
        self
    }
}

#[cfg(test)]
mod tests {
    use gitterrace_testkit::git_at;

    use crate::{Repo, resolve_permalink};

    /// Two histories merged: `old` root (2020) on a side branch, `new` root (2024) on main.
    fn two_roots() -> (tempfile::TempDir, String, String) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let d = tmp.path();
        let t24 = "2024-01-01T00:00:00+00:00";
        let t20 = "2020-01-01T00:00:00+00:00";
        git_at(d, t24, &["init", "-q", "-b", "main"]);
        git_at(d, t24, &["config", "user.name", "T"]);
        git_at(d, t24, &["config", "user.email", "t@example.com"]);
        std::fs::write(d.join("a.txt"), "a\n").expect("write");
        git_at(d, t24, &["add", "-A"]);
        git_at(d, t24, &["commit", "-q", "-m", "new root"]);
        let new = git_at(d, t24, &["rev-parse", "HEAD"]);
        git_at(d, t20, &["checkout", "-q", "--orphan", "side"]);
        git_at(d, t20, &["rm", "-q", "-rf", "."]);
        std::fs::create_dir(d.join("lib")).expect("mkdir");
        std::fs::write(d.join("lib/b.txt"), "b\n").expect("write");
        git_at(d, t20, &["add", "-A"]);
        git_at(d, t20, &["commit", "-q", "-m", "old root"]);
        let old = git_at(d, t20, &["rev-parse", "HEAD"]);
        git_at(d, t24, &["checkout", "-q", "main"]);
        git_at(d, t24, &["merge", "-q", "--allow-unrelated-histories", "-m", "merge", "side"]);
        (tmp, new, old)
    }

    #[test]
    fn id_is_the_oldest_root_and_survives_a_clone() {
        let (tmp, new, old) = two_roots();
        let repo = Repo::discover(tmp.path()).expect("open");
        assert_eq!(repo.id().as_deref(), Some(&old[..12]));
        assert_ne!(repo.id().as_deref(), Some(&new[..12]));

        let clone = tempfile::tempdir().expect("tempdir");
        let dst = clone.path().join("renamed");
        git_at(
            clone.path(),
            "2024-01-01T00:00:00+00:00",
            &["clone", "-q", &tmp.path().to_string_lossy(), &dst.to_string_lossy()],
        );
        assert_eq!(Repo::discover(&dst).expect("open").id(), repo.id());
    }

    #[test]
    fn empty_repo_has_no_id() {
        let tmp = tempfile::tempdir().expect("tempdir");
        git_at(tmp.path(), "2024-01-01T00:00:00+00:00", &["init", "-q"]);
        assert_eq!(Repo::discover(tmp.path()).expect("open").id(), None);
    }

    #[test]
    fn resolver_matches_id_sha_and_path() {
        let (tmp, _, old) = two_roots();
        let other = tempfile::tempdir().expect("tempdir");
        git_at(other.path(), "2024-01-01T00:00:00+00:00", &["init", "-q"]);
        let repos = vec![
            Repo::discover(other.path()).expect("open"),
            Repo::discover(tmp.path()).expect("open"),
        ];
        let id = repos[1].id().expect("id");
        let head = git_at(tmp.path(), "2024-01-01T00:00:00+00:00", &["rev-parse", "HEAD"]);
        let hit = |sha: &str, path| resolve_permalink(&repos, &id, sha, path).is_some();
        assert!(hit(&head, None));
        assert!(hit(&head, Some("lib/b.txt")));
        assert!(hit(&head, Some("lib")));
        assert!(hit(&old, Some("lib/b.txt")));
        assert!(!hit(&old, Some("a.txt")), "a.txt is not in the old root");
        assert!(!hit(&head, Some("../../etc/passwd")));
        assert!(!hit(&head, Some("lib/../a.txt")));
        assert!(!hit(&head[..12], None), "short sha is not a permalink");
        assert!(!hit(&"0".repeat(40), None));
        assert!(resolve_permalink(&repos, "000000000000", &head, None).is_none());
    }
}
