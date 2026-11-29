use gitterrace_testkit::{Fixture, git};

use axum::http::StatusCode;

use gitterrace_types::AnchorBasis;
use gitterrace_types::AnchorStatus;
use gitterrace_types::api::{FindingLines, NewFinding};

use crate::ApiState;
use crate::tests::{fixture, get};

/// A branch with one commit of its own, `main` moved on after the split.
fn forked() -> (tempfile::TempDir, ApiState) {
    let (d, _) = fixture();
    let p = d.path();
    git(p, &["checkout", "-q", "-b", "side", "HEAD~1"]);
    std::fs::write(p.join("side.txt"), "s\n").expect("write");
    git(p, &["add", "."]);
    git(p, &["commit", "-q", "-m", "feat: side"]);
    git(p, &["checkout", "-q", "main"]);
    let state = ApiState::open(p).expect("open");
    (d, state)
}

fn paths(c: &gitterrace_types::api::CompareResponse) -> Vec<&str> {
    c.files.iter().map(|f| f.path.as_str()).collect()
}

/// Two dots compare the two trees, three dots only what head did since the split.
#[test]
fn compare_three_dot_leaves_out_what_base_did_alone() {
    let (_d, s) = forked();
    let two = s.compare("main", Some("side"), None, Some(false), None).expect("two");
    let three = s.compare("main", Some("side"), None, Some(true), None).expect("three");
    assert!(paths(&two).contains(&"src/b.rs"), "{:?}", paths(&two));
    assert_eq!(paths(&three), ["side.txt"]);
    assert_ne!(two.from, three.from);
    assert!(three.files[0].hunks.is_some());
}

#[test]
fn compare_path_keeps_only_files_under_it() {
    let (_d, s) = forked();
    let c = s.compare("main", Some("side"), Some("src/"), Some(false), None).expect("compare");
    assert_eq!(paths(&c), ["src/b.rs"]);
    let none = s.compare("main", Some("side"), Some("sr"), Some(false), None).expect("compare");
    assert!(none.files.is_empty(), "a prefix is not a directory");
}

/// The caller cannot lift the diff cap, and hostile revs are refused like everywhere else.
#[test]
fn compare_stays_bounded_and_refuses_hostile_revs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let p = dir.path();
    let _ = Fixture::init(p).write("a.txt", "1\n").commit("one");
    let big = "x\n".repeat(gitterrace_config::Api::default().diff_lines + 10);
    std::fs::write(p.join("big.txt"), big).expect("write");
    git(p, &["add", "."]);
    git(p, &["commit", "-q", "-m", "big"]);
    let s = ApiState::open(p).expect("open");
    for asked in [None, Some(usize::MAX)] {
        let c = s.compare("HEAD~1", Some("HEAD"), None, Some(false), asked).expect("compare");
        let lines: usize =
            c.files.iter().flat_map(|f| f.hunks.iter().flatten()).map(|h| h.lines.len()).sum();
        assert!(lines <= gitterrace_config::Api::default().diff_lines, "{asked:?}");
        assert!(c.truncated, "{asked:?}");
        assert!(c.additions > lines as u64, "totals count the cut lines");
    }
    for rev in [":/one", "HEAD^{/one}"] {
        assert!(
            matches!(
                s.compare(rev, Some("HEAD"), None, Some(false), None),
                Err(crate::ApiError::BadRequest(_))
            ),
            "{rev}"
        );
        assert!(
            matches!(
                s.compare("HEAD", Some(rev), None, Some(false), None),
                Err(crate::ApiError::BadRequest(_))
            ),
            "{rev}"
        );
    }
    assert!(s.compare("nope", Some("HEAD"), None, Some(false), None).is_err());
}

#[test]
fn worktree_diff_lists_uncommitted_files_and_refuses_unknown_scopes() {
    let (d, s) = fixture();
    std::fs::write(d.path().join("a.txt"), "changed\n").expect("write");
    let w = s.worktree_diff(Some("all"), None).expect("worktree");
    assert_eq!(w.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["a.txt"]);
    for bad in ["", "everything", "ALL"] {
        assert!(
            matches!(s.worktree_diff(Some(bad), None), Err(crate::ApiError::BadRequest(_))),
            "{bad:?}"
        );
    }
}

/// Each scope reads its own pair of trees: a staged-only file and an unstaged-only file land
/// in their own scope and both in all, so a scope that read the wrong pair lists the wrong
/// files.
#[test]
fn worktree_diff_scopes_list_staged_unstaged_and_all_files() {
    let (d, s) = fixture();
    let p = d.path();
    std::fs::write(p.join("a.txt"), "staged\n").expect("write");
    git(p, &["add", "a.txt"]);
    std::fs::write(p.join("src/b.rs"), "fn unstaged() {}\n").expect("write");
    let paths = |scope: &str| {
        let w = s.worktree_diff(Some(scope), None).expect("worktree");
        assert_eq!(w.scope, scope);
        w.files.into_iter().map(|f| f.path).collect::<Vec<_>>()
    };
    assert_eq!(paths("staged"), ["a.txt"]);
    assert_eq!(paths("unstaged"), ["src/b.rs"]);
    assert_eq!(paths("all"), ["a.txt", "src/b.rs"]);
}

/// The working tree is this machine's, not the repository's: a public handle never reads it,
/// on either transport.
#[tokio::test]
async fn worktree_diff_is_refused_on_a_public_server() {
    let (d, s) = fixture();
    std::fs::write(d.path().join("a.txt"), "secret\n").expect("write");
    let s = s.committed_only();
    assert!(matches!(s.worktree_diff(Some("all"), None), Err(crate::ApiError::Forbidden(_))));
    let (st, v) = get(&s, "/worktree").await;
    assert_eq!(st, StatusCode::FORBIDDEN, "{v}");
    assert!(!v.to_string().contains("secret"));
    let (st, v) = get(&s, "/compare?base=HEAD~1").await;
    assert_eq!(st, StatusCode::OK, "{v}");
}

#[tokio::test]
async fn compare_endpoint_needs_a_base() {
    let (_d, s) = fixture();
    let (st, v) = get(&s, "/compare").await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v}");
    let (st, v) = get(&s, "/compare?base=HEAD~1&three_dot=true").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["three_dot"], true);
}

/// A checkpoint then an edit: `since` lists only the edited file, counts the rest and answers
/// the same JSON bytes as before when `since` is not given.
#[test]
fn worktree_since_a_checkpoint_lists_only_what_changed_after_it() {
    let (d, s) = fixture();
    let p = d.path();
    std::fs::write(p.join("a.txt"), "edited\n").expect("write");
    std::fs::write(p.join("src/b.rs"), "fn edited() {}\n").expect("write");
    let (id, new) = s.checkpoint_create("", false).expect("checkpoint");
    assert!(new && id.starts_with("cp-"));
    assert_eq!(s.checkpoint_create("", false).expect("again"), (id.clone(), false));
    std::fs::write(p.join("a.txt"), "edited twice\n").expect("write");
    let w = s.worktree_diff_since(Some("all"), None, Some(&id)).expect("since");
    assert_eq!(w.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["a.txt"]);
    assert_eq!((w.since.as_deref(), w.unchanged_files), (Some(id.as_str()), Some(1)));
    assert_eq!(w.content_gone.len(), 0);
    let plain =
        serde_json::to_value(s.worktree_diff(Some("all"), None).expect("plain")).expect("json");
    for k in ["since", "unchanged_files", "content_gone"] {
        assert!(plain.get(k).is_none(), "{k} must stay out of an answer without since");
    }
    assert!(matches!(
        s.worktree_diff_since(Some("all"), None, Some("cp-000000000000")),
        Err(crate::ApiError::CheckpointNotFound(_))
    ));
    assert!(matches!(
        s.worktree_diff_since(Some("staged"), None, Some(&id)),
        Err(crate::ApiError::BadRequest(_))
    ));
    let list = s.checkpoints().expect("list");
    assert!(list.persisted && list.checkpoints.len() == 1 && list.cap_bytes == 20 << 20);
    assert_eq!(list.checkpoints[0].files, 2);
}

/// A checkpoint of the working tree as it is, recorded as if taken `ago` seconds back.
fn checkpoint_ago(s: &ApiState, ago: i64) -> String {
    let snap = gitterrace_git::worktree_snapshot(&s.repo, 1 << 20, u64::MAX).expect("snap");
    let head = s.repo.resolve("HEAD").expect("head");
    let now = gitterrace_index::wall_clock();
    s.index.checkpoint_add_report(&snap, &head, false, "", 20 << 20, now - ago).expect("add").id
}

fn between(w: &gitterrace_types::api::WorktreeResponse) -> Vec<&str> {
    w.files.iter().map(|f| f.path.as_str()).collect()
}

/// Three checkpoints with edits between them: `until` lists what changed between two and
/// leaves the working tree out, and `since` as a duration picks the newest checkpoint at or
/// before that long ago.
#[test]
fn two_checkpoints_diff_and_a_duration_picks_the_base() {
    let (dir, srv) = fixture();
    let p = dir.path();
    std::fs::write(p.join("a.txt"), "one\ntwo\nthree\nfour\n").expect("write");
    let first = checkpoint_ago(&srv, 3600);
    std::fs::write(p.join("a.txt"), "one\ntwo\nthree\nfour\nfive\n").expect("write");
    std::fs::write(p.join("new.txt"), "new\n").expect("write");
    let second = checkpoint_ago(&srv, 600);
    std::fs::write(p.join("src/b.rs"), "fn other() {}\n").expect("write");
    let third = checkpoint_ago(&srv, 0);
    let all = Some("all");

    let w = srv.worktree_diff_until(all, None, Some(&first), Some(&second)).expect("between");
    assert_eq!(between(&w), ["a.txt", "new.txt"]);
    assert_eq!(
        (w.since.as_deref(), w.until.as_deref()),
        (Some(first.as_str()), Some(second.as_str()))
    );
    assert_eq!((w.additions, w.deletions), (2, 0));
    let a = w.files.iter().find(|f| f.path == "a.txt").expect("a");
    let hunks = a.hunks.as_deref().unwrap_or_default();
    assert!(hunks.iter().any(|h| h.lines.iter().any(|l| l.text == "five")), "{a:?}");

    // The working tree has moved on since the third checkpoint: `until` never reads it.
    std::fs::write(p.join("late.txt"), "late\n").expect("write");
    let w = srv.worktree_diff_until(all, None, Some(&second), Some(&third)).expect("later pair");
    assert_eq!(between(&w), ["src/b.rs"]);
    let same = srv.worktree_diff_until(all, None, Some(&third), Some(&third)).expect("same");
    assert!(same.files.is_empty() && same.unchanged_files == Some(3), "{:?}", same.unchanged_files);

    // 30m back is the first checkpoint (an hour old), 5m back the second (ten minutes old).
    let by_duration = |t: &str| srv.worktree_diff_until(all, None, Some(t), Some(&third));
    assert_eq!(by_duration("30m").expect("30m").since.as_deref(), Some(first.as_str()));
    assert_eq!(by_duration("5m").expect("5m").since.as_deref(), Some(second.as_str()));
    assert_eq!(by_duration("1h").expect("1h").since.as_deref(), Some(first.as_str()));
    assert_eq!(srv.resolve_since(&first).expect("id"), first, "an id passes through");
    assert_eq!(srv.resolve_since("5m").expect("pick"), second);
    let plain = srv.worktree_diff_since(all, None, Some("5m")).expect("since five minutes");
    assert!(plain.files.iter().any(|f| f.path == "late.txt"), "no until compares with now");
}

#[test]
fn since_outside_the_kept_range_or_missing_is_an_error() {
    let (d, s) = fixture();
    std::fs::write(d.path().join("a.txt"), "x\n").expect("write");
    let only = checkpoint_ago(&s, 120);
    let err = s.resolve_since("1h").expect_err("older than any checkpoint");
    let crate::ApiError::CheckpointNotFound(why) = &err else { panic!("{err:?}") };
    assert!(why.contains("1h") && why.contains("oldest"), "{why}");
    for bad in ["30s", "8d", "0m"] {
        assert!(matches!(s.resolve_since(bad), Err(crate::ApiError::BadRequest(_))), "{bad}");
    }
    assert!(matches!(
        s.worktree_diff_until(Some("all"), None, Some(&only), Some("cp-000000000000")),
        Err(crate::ApiError::CheckpointNotFound(_))
    ));
    assert!(matches!(
        s.worktree_diff_until(Some("all"), None, Some("cp-000000000000"), Some(&only)),
        Err(crate::ApiError::CheckpointNotFound(_))
    ));
    assert!(matches!(
        s.worktree_diff_until(Some("all"), None, None, Some(&only)),
        Err(crate::ApiError::BadRequest(_))
    ));
    assert!(matches!(
        s.worktree_diff_until(Some("staged"), None, Some(&only), Some(&only)),
        Err(crate::ApiError::BadRequest(_))
    ));
}

/// The routes take `until` and a duration `since`, and answer 404 for a checkpoint not kept.
#[tokio::test]
async fn the_worktree_route_takes_until_and_a_duration() {
    let (d, s) = fixture();
    std::fs::write(d.path().join("a.txt"), "x\n").expect("write");
    let one = checkpoint_ago(&s, 3600);
    std::fs::write(d.path().join("a.txt"), "y\n").expect("write");
    let two = checkpoint_ago(&s, 0);
    let (st, v) = get(&s, &format!("/worktree?since={one}&until={two}")).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(
        (v["since"].as_str(), v["until"].as_str()),
        (Some(one.as_str()), Some(two.as_str()))
    );
    let (st, v) = get(&s, &format!("/worktree?since=30m&until={two}")).await;
    assert_eq!((st, v["since"].as_str()), (StatusCode::OK, Some(one.as_str())));
    let (st, v) = get(&s, "/worktree?since=3d").await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("checkpoint_not_found"))
    );
    let (st, _) = get(&s, "/worktree?since=1s").await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[test]
fn viewed_marks_round_trip_through_the_state() {
    let (_d, s) = fixture();
    s.viewed_set(&[("a.txt".to_owned(), "9f2c41ab77d0e1c3".to_owned())], true).expect("set");
    let v = s.viewed().expect("viewed").viewed;
    assert_eq!((v[0].path.as_str(), v[0].patch.as_str()), ("a.txt", "9f2c41ab77d0e1c3"));
    s.viewed_set(&[("a.txt".to_owned(), String::new())], false).expect("clear");
    assert_eq!(s.viewed().expect("viewed").viewed.len(), 0);
}

/// Checkpoints and marks are this machine's: a public handle refuses the reads and the writes,
/// and the routes answer 403.
#[tokio::test]
async fn checkpoints_and_viewed_are_refused_on_a_public_server() {
    let (_d, s) = fixture();
    let s = s.committed_only();
    assert!(matches!(s.checkpoints(), Err(crate::ApiError::Forbidden(_))));
    assert!(matches!(s.viewed(), Err(crate::ApiError::Forbidden(_))));
    assert!(matches!(s.checkpoint_create("", false), Err(crate::ApiError::Forbidden(_))));
    assert!(matches!(s.viewed_set(&[], true), Err(crate::ApiError::Forbidden(_))));
    for uri in ["/checkpoints", "/viewed", "/worktree?since=cp-1"] {
        let (st, v) = get(&s, uri).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{uri}: {v}");
    }
}

#[test]
fn checkpoints_are_off_when_the_cap_is_zero() {
    let (d, s) = fixture();
    std::fs::write(d.path().join("a.txt"), "x\n").expect("write");
    let cfg = gitterrace_config::parse("[review]\ncheckpoint_mb = 0\n").expect("parse").config;
    let s = s.configured(&cfg);
    let l = s.checkpoints().expect("list");
    assert!(!l.persisted && l.checkpoints.is_empty() && l.cap_bytes == 0);
    assert!(matches!(s.checkpoint_create("", false), Err(crate::ApiError::BadRequest(_))));
}

fn new_finding(path: Option<&str>, lines: Option<(u32, u32)>, note: &str) -> NewFinding {
    NewFinding {
        kind: if lines.is_some() { "line" } else { "file" }.to_owned(),
        lines: lines.map(|(start, end)| FindingLines { end, start }),
        note: note.to_owned(),
        path: path.map(str::to_owned),
        query: None,
        rev: "HEAD".to_owned(),
        sha: None,
    }
}

/// The basket round trip: add, list with anchors computed on read, remove by id, clear.
#[test]
fn findings_round_trip_with_anchors_computed_on_read() {
    let (d, s) = fixture();
    assert_eq!(s.findings().expect("empty").count, 0);
    let first = new_finding(Some("a.txt"), Some((1, 1)), "look \u{1b}here");
    let id = s.finding_add(&first).expect("add");
    assert!(id.starts_with("f-"));
    let long = "x".repeat(2000);
    let big = s.finding_add(&new_finding(Some("a.txt"), None, &long)).expect("add");
    let r = s.findings().expect("list");
    assert_eq!((r.count, r.persisted, r.cap_entries), (2, true, 500));
    assert_eq!(r.findings[0].note, "look here");
    assert_eq!(r.findings[1].note.len(), 2000);
    assert_eq!(r.findings[0].anchor.status, AnchorStatus::Untouched);
    assert_eq!(r.findings[0].anchor.checked_against, AnchorBasis::Worktree);
    std::fs::write(d.path().join("a.txt"), "edited\n").expect("write");
    let r = s.findings().expect("list");
    assert_eq!(r.findings[0].anchor.status, AnchorStatus::LinesEdited);
    assert_eq!(r.findings[1].anchor.status, AnchorStatus::FileChanged);
    assert_eq!(s.findings_by_id(std::slice::from_ref(&big)).expect("by id").len(), 1);
    assert!(s.findings_by_id(&["f-nope".to_owned()]).is_err());
    assert_eq!(s.findings_remove(&[id]).expect("remove"), 1);
    assert_eq!(s.findings_remove(&[]).expect("clear"), 1);
    assert_eq!(s.findings().expect("list").count, 0);
}

/// A note over the byte limit is refused with the limit named, never stored cut: 1500 two-byte
/// characters fit a 2000 UTF-16 unit box but not 2000 bytes. A note at the limit is stored whole.
#[test]
fn a_note_over_the_byte_limit_is_refused_and_one_at_it_is_stored_whole() {
    let (_d, s) = fixture();
    let over = "\u{e9}".repeat(1500);
    match s.finding_add(&new_finding(Some("a.txt"), None, &over)) {
        Err(crate::ApiError::BadRequest(m)) => assert!(m.contains("2000"), "{m}"),
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(s.findings().expect("list").count, 0);
    let at = "\u{e9}".repeat(1000);
    s.finding_add(&new_finding(Some("a.txt"), None, &at)).expect("add");
    assert_eq!(s.findings().expect("list").findings[0].note, at);
}

#[test]
fn findings_refuse_what_the_repository_does_not_hold() {
    let (_d, s) = fixture();
    let bad = |n: NewFinding| matches!(s.finding_add(&n), Err(crate::ApiError::BadRequest(_)));
    assert!(bad(new_finding(Some("nope.txt"), None, "")));
    assert!(bad(new_finding(Some("../a.txt"), None, "")));
    assert!(bad(new_finding(None, Some((1, 1)), "")));
    assert!(bad(new_finding(Some("a.txt"), Some((3, 2)), "")));
    assert!(bad(NewFinding { kind: "review".into(), ..new_finding(None, None, "") }));
    assert!(bad(NewFinding { kind: "nonsense".into(), ..new_finding(None, None, "") }));
    assert!(matches!(
        s.finding_add(&NewFinding { rev: "no-such-rev".into(), ..new_finding(None, None, "") }),
        Err(crate::ApiError::Git(_))
    ));
    assert_eq!(s.findings().expect("list").count, 0);
}

#[test]
fn the_basket_cap_comes_from_the_setting() {
    let (_d, s) = fixture();
    let cfg = gitterrace_config::parse("[review]\nfindings_entries = 2\n").expect("parse").config;
    let s = s.configured(&cfg);
    for i in 0..3 {
        s.finding_add(&new_finding(Some("a.txt"), None, &format!("n{i}"))).expect("add");
    }
    let r = s.findings().expect("list");
    assert_eq!(r.cap_entries, 2);
    assert_eq!(r.findings.iter().map(|f| f.note.as_str()).collect::<Vec<_>>(), ["n1", "n2"]);
}

/// Findings are this machine's: a public handle refuses the read and every write, and the
/// route answers 403.
#[tokio::test]
async fn findings_are_refused_on_a_public_server() {
    let (_d, s) = fixture();
    let s = s.committed_only();
    assert!(matches!(s.findings(), Err(crate::ApiError::Forbidden(_))));
    assert!(matches!(s.findings_by_id(&[]), Err(crate::ApiError::Forbidden(_))));
    assert!(matches!(s.findings_remove(&[]), Err(crate::ApiError::Forbidden(_))));
    assert!(matches!(
        s.finding_add(&new_finding(None, None, "")),
        Err(crate::ApiError::Forbidden(_))
    ));
    let (st, v) = get(&s, "/findings").await;
    assert_eq!(st, StatusCode::FORBIDDEN, "{v}");
}

/// A finding on `a.txt` whose file then changes only in the working tree, read with
/// `worktree_enabled` off in the file or for this repository alone: no answer carries a state
/// derived from the working tree, the read is refused like the page's own route.
#[test]
fn findings_are_refused_when_the_worktree_switch_is_off() {
    for cfg in [
        "[features]\nworktree_enabled = false\n",
        "[repo.\"NAME\".features]\nworktree_enabled = false\n",
    ] {
        let (d, s) = fixture();
        let id = s.finding_add(&new_finding(Some("a.txt"), Some((1, 1)), "n")).expect("add");
        std::fs::write(d.path().join("a.txt"), "edited\n").expect("write");
        let name = d.path().file_name().expect("name").to_string_lossy().into_owned();
        let on = s.findings().expect("on by default");
        assert_eq!(on.findings[0].anchor.status, AnchorStatus::LinesEdited);
        let cfg = gitterrace_config::parse(&cfg.replace("NAME", &name)).expect("parse").config;
        let s = s.configured(&cfg);
        assert!(matches!(s.findings(), Err(crate::ApiError::Forbidden(_))), "{cfg:?}");
        assert!(matches!(s.findings_by_id(&[id]), Err(crate::ApiError::Forbidden(_))));
    }
}

/// The other repository of a per-repository override keeps its basket.
#[test]
fn a_repository_override_leaves_other_repositories_their_findings() {
    let (d, s) = fixture();
    let cfg = gitterrace_config::parse("[repo.elsewhere.features]\nworktree_enabled = false\n")
        .expect("parse")
        .config;
    let s = s.configured(&cfg);
    assert!(s.findings().is_ok(), "{:?}", d.path());
}
