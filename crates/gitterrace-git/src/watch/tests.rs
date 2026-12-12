use gitterrace_testkit::git;
use std::fs;
use std::path::Path;

use super::{Watcher, epoch_by};
use crate::Repo;

/// The class "a `.git` made again looks unchanged": a filesystem that keeps the birth time
/// of a name made again (Windows file tunneling) and has no device number must still tell
/// the folders apart by the file index the identity source reports.
#[test]
fn a_folder_made_again_with_the_same_birth_time_has_another_epoch() {
    let at = |index: u64| move |_: &Path| Some((0, index, 1_000_u128));
    let (git, common) = (Path::new("g"), Path::new("c"));
    assert_ne!(epoch_by(git, common, at(1)), epoch_by(git, common, at(2)));
    assert_eq!(epoch_by(git, common, at(1)), epoch_by(git, common, at(1)));
    assert_ne!(epoch_by(git, common, at(1)), epoch_by(git, common, |_: &Path| None));
}

fn commit(dir: &Path, file: &str, body: &str) {
    fs::write(dir.join(file), body).expect("write");
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", body]);
}

fn quiet(repo: &Repo) -> Watcher {
    let mut w = repo.watcher();
    w.racy = std::time::Duration::ZERO;
    w
}

fn base() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().expect("tmp");
    let dir = tmp.path().join("r");
    fs::create_dir(&dir).expect("mkdir");
    git(&dir, &["init", "-q", "-b", "main"]);
    commit(&dir, "a", "one");
    (tmp, dir)
}

#[test]
fn every_change_kind_flips_the_fingerprint() {
    let (_tmp, dir) = base();
    let repo = Repo::discover(&dir).expect("open");
    let mut w = quiet(&repo);
    let mut last = w.fingerprint();
    let step = |what: &str, w: &mut Watcher, last: &mut u64| {
        let now = w.fingerprint();
        assert_ne!(now, *last, "{what} must flip the fingerprint");
        *last = now;
    };

    commit(&dir, "a", "two");
    step("commit", &mut w, &mut last);
    git(&dir, &["branch", "side"]);
    step("branch", &mut w, &mut last);
    git(&dir, &["branch", "feature/deep/x"]);
    step("branch in a new subdirectory", &mut w, &mut last);
    git(&dir, &["branch", "feature/deep/y"]);
    step("branch in an existing subdirectory", &mut w, &mut last);
    git(&dir, &["tag", "v1"]);
    step("tag", &mut w, &mut last);
    git(&dir, &["pack-refs", "--all", "--prune"]);
    step("packing refs", &mut w, &mut last);
    git(&dir, &["branch", "-D", "side"]);
    step("deleting a packed branch", &mut w, &mut last);
    git(&dir, &["checkout", "-q", "feature/deep/x"]);
    step("checkout", &mut w, &mut last);
    fs::write(dir.join("a"), "dirty").expect("write");
    git(&dir, &["stash", "-q"]);
    step("stash", &mut w, &mut last);
    fs::write(dir.join("b"), "new").expect("write");
    git(&dir, &["add", "b"]);
    step("staging", &mut w, &mut last);
    fs::write(dir.join(".git/MERGE_HEAD"), "x\n").expect("write");
    step("operation marker", &mut w, &mut last);
    fs::remove_file(dir.join(".git/MERGE_HEAD")).expect("rm");
    step("operation marker removed", &mut w, &mut last);
    let wt = dir.parent().expect("parent").join("wt");
    git(&dir, &["worktree", "add", "-q", wt.to_str().expect("utf8"), "-b", "wtb"]);
    step("worktree added", &mut w, &mut last);
    commit(&wt, "w", "in worktree");
    step("commit in a linked worktree", &mut w, &mut last);
    git(&dir, &["worktree", "remove", "--force", wt.to_str().expect("utf8")]);
    step("worktree removed", &mut w, &mut last);
}

#[test]
fn parts_name_what_moved() {
    let (_tmp, dir) = base();
    let repo = Repo::discover(&dir).expect("open");
    let mut w = quiet(&repo);
    let mut last = w.parts();
    let mut moved = |w: &mut Watcher| {
        let now = w.parts();
        let names = now.changed_since(&last);
        last = now;
        names
    };
    fs::write(dir.join("b"), "x").expect("write");
    git(&dir, &["add", "b"]);
    assert_eq!(moved(&mut w), ["index"], "staging moves the index only");
    git(&dir, &["commit", "-qm", "two"]);
    let names = moved(&mut w);
    assert!(names.contains(&"refs") && !names.contains(&"head"), "{names:?}");
    git(&dir, &["checkout", "-q", "--detach"]);
    assert!(moved(&mut w).contains(&"head"), "detaching moves HEAD");
    fs::write(dir.join("a"), "dirty").expect("write");
    git(&dir, &["stash", "-q"]);
    assert!(moved(&mut w).contains(&"stash"));
    let wt = dir.parent().expect("parent").join("wt2");
    git(&dir, &["worktree", "add", "-q", wt.to_str().expect("utf8"), "-b", "w2"]);
    assert!(moved(&mut w).contains(&"worktrees"));
    assert!(moved(&mut w).is_empty(), "a quiet tick names nothing");
}

#[test]
fn unchanged_repository_is_stable_and_stat_only() {
    let (_tmp, dir) = base();
    git(&dir, &["branch", "feature/x"]);
    let repo = Repo::discover(&dir).expect("open");
    let mut w = quiet(&repo);
    let first = w.fingerprint();
    assert!(w.last_cost().dir_listings > 0, "the first tick lists the ref tree");
    for _ in 0..5 {
        assert_eq!(w.fingerprint(), first);
        assert_eq!(w.last_cost().dir_listings, 0, "a quiet tick lists nothing");
    }
}

#[test]
fn recent_changes_are_not_hidden_by_a_coarse_clock() {
    let (_tmp, dir) = base();
    let repo = Repo::discover(&dir).expect("open");
    let mut w = repo.watcher();
    let a = w.fingerprint();
    git(&dir, &["branch", "one"]);
    let b = w.fingerprint();
    git(&dir, &["branch", "two"]);
    let c = w.fingerprint();
    assert!(a != b && b != c, "back to back ref changes are all seen");
}

/// The epoch moves when `.git` is made again under the same path and on nothing a git
/// command does. Red when the epoch hashes only stamps a commit also moves (a server would
/// reopen on every commit) or misses the git directory's identity (a re-init with a
/// same-sized HEAD and refs reads as no change). Second catch: a `.git` replaced by a
/// fresh clone moved into place, the `rm -rf .git && git clone` case.
#[test]
fn the_epoch_moves_on_a_git_dir_made_again_and_on_nothing_else() {
    let (tmp, dir) = base();
    let repo = Repo::discover(&dir).expect("open");
    let mut w = quiet(&repo);
    let first = w.parts();
    commit(&dir, "a", "two");
    git(&dir, &["gc", "-q"]);
    git(&dir, &["pack-refs", "--all"]);
    let after_git = w.parts();
    assert_eq!(after_git.epoch, first.epoch, "git commands keep the epoch");
    assert!(!after_git.changed_since(&first).contains(&"epoch"));

    fs::remove_dir_all(dir.join(".git")).expect("rm .git");
    git(&dir, &["init", "-q", "-b", "main"]);
    commit(&dir, "a", "one");
    let reinit = w.parts();
    assert!(reinit.changed_since(&after_git).contains(&"epoch"), "a re-init moves it");

    let other = tmp.path().join("other");
    git(tmp.path(), &["clone", "-q", dir.to_str().expect("utf8"), "other"]);
    fs::remove_dir_all(dir.join(".git")).expect("rm .git");
    fs::rename(other.join(".git"), dir.join(".git")).expect("move the clone in");
    assert_ne!(w.parts().epoch, reinit.epoch, "a clone moved into place moves it");
}

#[test]
fn a_vanished_ref_directory_is_forgotten() {
    let (_tmp, dir) = base();
    git(&dir, &["branch", "gone/x"]);
    let repo = Repo::discover(&dir).expect("open");
    let mut w = quiet(&repo);
    let with = w.fingerprint();
    git(&dir, &["branch", "-D", "gone/x"]);
    fs::remove_dir_all(dir.join(".git/refs/heads/gone")).ok();
    assert_ne!(w.fingerprint(), with);
    assert!(!w.dirs.keys().any(|p| p.ends_with("gone")));
}
