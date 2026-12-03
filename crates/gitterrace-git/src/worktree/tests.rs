use gitterrace_testkit::{Fixture, git};

use crate::{ChangeKind, Repo, worktree_diff};

#[test]
fn a_bare_repository_is_never_dirty() {
    let dir = tempfile::tempdir().expect("tempdir");
    let src = dir.path().join("src");
    std::fs::create_dir(&src).expect("mkdir");
    git(&src, &["init", "-q", "-b", "main"]);
    std::fs::write(src.join("a.txt"), "1\n").expect("write");
    git(&src, &["add", "."]);
    git(&src, &["commit", "-qm", "init"]);
    let bare = dir.path().join("bare.git");
    git(dir.path(), &["clone", "-q", "--bare", "src", bare.to_str().expect("utf8")]);
    let repo = Repo::discover(&bare).expect("repo");
    assert!(!crate::is_dirty(&repo));
    assert_eq!(crate::worktree_signature(&repo).expect("sig"), 0);
    assert!(worktree_diff(&repo).expect("diff").is_empty());
}

#[test]
fn shows_staged_unstaged_untracked_and_deleted() {
    let dir = tempfile::tempdir().expect("tempdir");
    let p = dir.path();
    git(p, &["init", "-q", "-b", "main"]);
    for (n, c) in [("a.txt", "1\n2\n3\n"), ("b.txt", "x\n"), ("c.txt", "y\n")] {
        std::fs::write(p.join(n), c).expect("write");
    }
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "init"]);
    let repo = Repo::discover(p).expect("repo");
    assert!(!crate::is_dirty(&repo));
    std::fs::write(p.join("a.txt"), "1\ntwo\n3\n").expect("write");
    std::fs::write(p.join("b.txt"), "staged\n").expect("write");
    git(p, &["add", "b.txt"]);
    std::fs::remove_file(p.join("c.txt")).expect("rm");
    std::fs::write(p.join("new.txt"), "n\n").expect("write");
    assert!(crate::is_dirty(&repo));
    let d = worktree_diff(&repo).expect("diff");
    let kind = |n: &str| d.iter().find(|f| f.path == n).map(|f| f.kind);
    assert_eq!(kind("a.txt"), Some(ChangeKind::Modified));
    assert_eq!(kind("b.txt"), Some(ChangeKind::Modified));
    assert_eq!(kind("c.txt"), Some(ChangeKind::Deleted));
    assert_eq!(kind("new.txt"), Some(ChangeKind::Added));
    let a = d.iter().find(|f| f.path == "a.txt").expect("a");
    assert_eq!((a.additions, a.deletions), (1, 1));
    assert!(!p.join(".git/index.lock").exists());
}

#[test]
fn signature_moves_on_edit_and_new_file_only() {
    let dir = tempfile::tempdir().expect("tempdir");
    let p = dir.path();
    let _ = Fixture::init(p).write("a.txt", "1\n").commit("init");
    let repo = Repo::discover(p).expect("repo");
    let sig = || crate::worktree_signature(&repo).expect("sig");
    let clean = sig();
    assert_eq!(sig(), clean, "an untouched tree is stable");
    std::fs::write(p.join("a.txt"), "changed\n").expect("write");
    let edited = sig();
    assert_ne!(edited, clean, "editing a tracked file");
    std::fs::write(p.join("a.txt"), "changed again\n").expect("write");
    let again = sig();
    assert_ne!(again, edited, "editing a modified file again");
    std::fs::write(p.join("new.txt"), "n\n").expect("write");
    assert_ne!(sig(), again, "a new untracked file");
}

#[test]
#[cfg(unix)]
fn large_file_listed_without_reading_it() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let p = dir.path();
    let _ = Fixture::init(p).write("a.txt", "a\n").commit("init");
    // Unreadable, so any read fails and the file would be skipped: listing it proves
    // the size cap ran on metadata alone.
    let big = p.join("dump.sql");
    std::fs::File::create(&big)
        .and_then(|f| f.set_len(2 * super::WORKTREE_DIFF_BYTES))
        .expect("sparse");
    std::fs::set_permissions(&big, std::fs::Permissions::from_mode(0o000)).expect("chmod");
    let d = worktree_diff(&Repo::discover(p).expect("repo")).expect("diff");
    let f = d.iter().find(|f| f.path == "dump.sql").expect("listed");
    assert!(f.binary && f.hunks.is_empty());
}

#[test]
#[cfg(unix)]
fn symlinked_directory_is_not_followed() {
    let outside = tempfile::tempdir().expect("tempdir");
    std::fs::write(outside.path().join("secret.txt"), "secret\n").expect("write");
    let dir = tempfile::tempdir().expect("tempdir");
    let p = dir.path();
    git(p, &["init", "-q", "-b", "main"]);
    std::fs::create_dir(p.join("docs")).expect("dir");
    std::fs::write(p.join("docs/secret.txt"), "public\n").expect("write");
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "init"]);
    std::fs::remove_dir_all(p.join("docs")).expect("rm");
    std::os::unix::fs::symlink(outside.path(), p.join("docs")).expect("link");
    let d = worktree_diff(&Repo::discover(p).expect("repo")).expect("diff");
    let leaked =
        d.iter().flat_map(|f| &f.hunks).flat_map(|h| &h.lines).any(|l| l.text.contains("secret"));
    assert!(!leaked, "{d:?}");
}

/// A link in the tree reads as its target's path text, never the target's bytes.
#[test]
#[cfg(unix)]
fn a_symlink_shows_its_target_path_and_never_the_target_content() {
    let outside = tempfile::tempdir().expect("tempdir");
    let secret = outside.path().join("passwd");
    std::fs::write(&secret, "root:x:0:0-secret-body\n").expect("write");
    let dir = tempfile::tempdir().expect("tempdir");
    let f = Fixture::init(dir.path()).write("a.txt", "a\n");
    let p = f.commit("feat: one").path().to_path_buf();
    std::os::unix::fs::symlink(&secret, p.join("link")).expect("link");
    let d = worktree_diff(&Repo::discover(&p).expect("repo")).expect("diff");
    let text: String =
        d.iter().flat_map(|f| &f.hunks).flat_map(|h| &h.lines).map(|l| l.text.clone()).collect();
    assert!(text.contains("passwd"), "the link text is listed: {d:?}");
    assert!(!text.contains("secret-body"), "{d:?}");
}

/// Guard class: a list read for its counts keeps no diff text, whichever read builds it (the
/// scopes against HEAD, the comparison with a checkpoint), and counts what the full read counts.
#[test]
fn a_summary_counts_the_same_lines_and_keeps_no_hunks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let p = dir.path();
    let _ = Fixture::init(p).write("a.txt", "1\n2\n").commit("init");
    std::fs::write(p.join("a.txt"), "1\nx\ny\n").expect("write");
    std::fs::write(p.join("new.txt"), "n\n").expect("write");
    let repo = Repo::discover(p).expect("repo");
    let head = repo.resolve("HEAD").expect("head");
    let counts = |files: &[crate::FileDiff]| -> Vec<(String, ChangeKind, u32, u32)> {
        files.iter().map(|f| (f.path.clone(), f.kind, f.additions, f.deletions)).collect()
    };
    let all = crate::WorktreeScope::All;
    let full = crate::worktree_listed(&repo, all).expect("list").files;
    let since = crate::worktree_diff_since(&repo, &[], &head, false).expect("since").files;
    assert_eq!(full.len(), 2, "{full:?}");
    assert!(full.iter().chain(&since).all(|f| !f.hunks.is_empty()), "the full reads keep hunks");

    let summary = crate::worktree_summary(&repo, all).expect("summary").files;
    let summary_since = crate::worktree_summary_since(&repo, &[], &head, false).expect("s").files;
    assert_eq!(counts(&summary), counts(&full));
    assert_eq!(counts(&summary_since), counts(&since));
    assert!(summary.iter().chain(&summary_since).all(|f| f.hunks.is_empty()), "{summary:?}");
}
