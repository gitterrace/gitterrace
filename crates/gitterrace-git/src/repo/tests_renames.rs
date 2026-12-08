//! The index's merge rename limit: which renames a large merge pairs (as git does), and that
//! every other commit reads exactly as pages read it.

use gitterrace_testkit::git_at;
use std::collections::BTreeMap;
use std::fs;

use crate::Repo;
use crate::diff::{MERGE_RENAME_LIMIT, Renames};
use crate::repo::tests::{T0, commit, numbered, reference, write};

/// A side branch that moves `n` files into `moved/`, the first `edited` of them also edited,
/// and is merged back, so the merge's first-parent diff adds and deletes `n` files each. Then
/// non-merge commits with edited and identical renames. gix applies the limit to the pairs
/// left after identical ones are matched, so the edited moves are what crosses it.
fn merged_moves(d: &std::path::Path, n: usize, edited: usize) {
    git_at(d, T0, &["init", "-q", "-b", "main"]);
    for i in 0..n {
        write(d, &format!("a/{i:03}.txt"), &numbered(20 + i));
    }
    commit(d, "root");
    git_at(d, T0, &["checkout", "-q", "-b", "side"]);
    fs::create_dir(d.join("moved")).expect("mkdir");
    for i in 0..n {
        fs::rename(d.join(format!("a/{i:03}.txt")), d.join(format!("moved/{i:03}.txt")))
            .expect("move");
    }
    for i in 0..edited {
        write(d, &format!("moved/{i:03}.txt"), &format!("{}edited\n", numbered(20 + i)));
    }
    commit(d, "move everything");
    git_at(d, T0, &["checkout", "-q", "main"]);
    write(d, "other.txt", "x\n");
    commit(d, "main moves on");
    git_at(d, T0, &["merge", "-q", "--no-ff", "-m", "merge side", "side"]);
    fs::rename(d.join("other.txt"), d.join("other2.txt")).expect("rename");
    write(d, "moved/001.txt", &format!("{}more\n", numbered(21)));
    fs::rename(d.join("moved/001.txt"), d.join("moved/one.txt")).expect("rename");
    commit(d, "plain renames");
}

fn kinds(repo: &Repo, id: &str, renames: Renames) -> Vec<String> {
    let gix = repo.repo();
    let commit = gix.find_commit(repo.full_id(&gix, id).expect("id")).expect("commit");
    let mut cache = crate::diff::resource_cache(&gix).expect("cache");
    let files = crate::diff::changes_with(
        &gix,
        &commit,
        false,
        crate::MAX_TEXT_BYTES,
        &mut cache,
        None,
        renames,
    )
    .expect("diff");
    let mut out: Vec<String> =
        files.iter().map(|f| format!("{:?} {} {:?}", f.kind, f.path, f.old_path)).collect();
    out.sort();
    out
}

/// Guard class: the index's rename rule reaching beyond large merges. Every non-merge commit
/// (renames edited and identical included) diffs byte for byte as pages diff it.
#[test]
fn non_merge_commits_diff_the_same_for_the_index_and_for_pages() {
    let tmp = tempfile::tempdir().expect("tmp");
    let d = tmp.path();
    merged_moves(d, MERGE_RENAME_LIMIT + 2, MERGE_RENAME_LIMIT + 1);
    let repo = Repo::discover(d).expect("repo");
    let gix = repo.repo();
    let mut checked = 0;
    for id in repo.rev_list("HEAD").expect("rev_list") {
        let commit = gix.find_commit(repo.full_id(&gix, &id).expect("id")).expect("commit");
        if commit.parent_ids().nth(1).is_some() {
            continue;
        }
        let mut cache = crate::diff::resource_cache(&gix).expect("cache");
        let mut run = |r| {
            let files = crate::diff::changes_with(
                &gix,
                &commit,
                false,
                crate::MAX_TEXT_BYTES,
                &mut cache,
                None,
                r,
            )
            .expect("diff");
            format!("{files:?}")
        };
        assert_eq!(run(Renames::Index), run(Renames::Full), "commit {id}");
        checked += 1;
    }
    assert_eq!(checked, 4);
}

/// A merge past the limit pairs renames as `git diff -M -l<limit>` does: identical content,
/// then unique basenames at git's stricter similarity, and nothing more. Every move here keeps
/// its basename, so the edited ones pair too, on both sides of the limit.
#[test]
fn a_large_merge_pairs_renames_as_git_does_at_the_limit() {
    let over = MERGE_RENAME_LIMIT + 1;
    for (n, edited) in [(over + 2, over), (4_usize, 2_usize)] {
        let tmp = tempfile::tempdir().expect("tmp");
        let d = tmp.path();
        merged_moves(d, n, edited);
        let repo = Repo::discover(d).expect("repo");
        let merge = git_at(d, T0, &["rev-parse", "HEAD^"]);
        let merge = merge.trim();
        let limit = format!("-l{MERGE_RENAME_LIMIT}");
        let parent = format!("{merge}^1");
        let raw = git_at(d, T0, &["diff", "--name-status", "-M", &limit, &parent, merge]);
        let mut want: Vec<String> = raw
            .lines()
            .map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                match f[0].chars().next() {
                    Some('R') => format!("Renamed {} Some({:?})", f[2], f[1]),
                    Some('A') => format!("Added {} None", f[1]),
                    Some('D') => format!("Deleted {} None", f[1]),
                    _ => format!("Modified {} None", f[1]),
                }
            })
            .collect();
        want.sort();
        let index = kinds(&repo, merge, Renames::Index);
        assert_eq!(index, want, "n {n}");
        assert!(index.contains(&"Renamed moved/000.txt Some(\"a/000.txt\")".to_owned()));
        assert_eq!(kinds(&repo, merge, Renames::Full), want, "n {n}");
    }
}

/// Guard class: the rename tracker's notion of identical content drifting from ours. A rename
/// read as a pure move skips the blob diff and counts nothing changed, so an edited rename
/// misread that way loses its added line. Both kinds count exactly as `git log --numstat -M`.
#[test]
fn edited_and_identical_renames_count_lines_as_git_does() {
    let tmp = tempfile::tempdir().expect("tmp");
    let d = tmp.path();
    // One edited move on the side branch: the later edit of moved/001.txt is then its only one.
    merged_moves(d, 4, 1);
    let repo = Repo::discover(d).expect("repo");
    let head = git_at(d, T0, &["rev-parse", "HEAD"]).trim().to_owned();
    let want = &reference(d)[&head];
    assert_eq!(want["moved/one.txt"], (1, 0, Some("moved/001.txt".to_owned())));
    assert_eq!(want["other2.txt"], (0, 0, Some("other.txt".to_owned())));
    let got: BTreeMap<_, _> = repo
        .numstat_many(std::slice::from_ref(&head))
        .expect("numstat")
        .remove(0)
        .expect("readable")
        .into_iter()
        .map(|f| (f.path, (f.additions, f.deletions, f.old_path)))
        .collect();
    assert_eq!(&got, want);
}
