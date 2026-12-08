//! The matcher on a real commit from a fixture repository and on synthetic sessions.

use gitterrace_agents::{Edit, Session, line_hash};
use gitterrace_git::Repo;
use gitterrace_testkit::Fixture;
use gitterrace_types::api::SessionConfidence;

use super::{CommitFacts, CommitFile, link_sessions};

const ROOT: &str = "/w/repo";
const COMMIT: i64 = 1_000_000;

fn hashes(lines: &[&str]) -> Vec<u64> {
    lines.iter().filter_map(|l| line_hash(l)).collect()
}

fn session(id: &str, edits: Vec<Edit>) -> Session {
    Session {
        id: id.to_owned(),
        cwd: ROOT.to_owned(),
        branch: "main".to_owned(),
        start: COMMIT - 600,
        end: COMMIT - 10,
        prompts: 1,
        first_prompt: "p".to_owned(),
        edits,
        omitted_edits: 0,
        too_long: 0,
        cut: false,
    }
}

fn edit(path: &str, ts: i64, lines: &[&str]) -> Edit {
    Edit { path: path.to_owned(), ts, hashes: hashes(lines), offset: 0 }
}

const LINES: [&str; 4] = [
    "let first = compute_first();",
    "let second = compute_second();",
    "let third = compute_third();",
    "let fourth = compute_fourth();",
];

fn facts(lines: &[&str]) -> CommitFacts {
    CommitFacts {
        time: COMMIT,
        parent_time: Some(COMMIT - 3600),
        dirs: vec![ROOT.to_owned()],
        files: vec![CommitFile { path: "src/a.rs".to_owned(), hashes: hashes(lines) }],
    }
}

fn confidence(sessions: &[Session], f: &CommitFacts) -> Vec<(String, SessionConfidence)> {
    link_sessions(sessions, f).into_iter().map(|m| (m.session.id.clone(), m.confidence)).collect()
}

#[test]
fn a_session_with_all_the_added_lines_is_exact() {
    let s = session("a", vec![edit("/w/repo/src/a.rs", COMMIT - 100, &LINES)]);
    assert_eq!(confidence(&[s], &facts(&LINES)), [("a".to_owned(), SessionConfidence::Exact)]);
}

#[test]
fn a_session_the_user_edited_after_is_partial() {
    let s = session("a", vec![edit("/w/repo/src/a.rs", COMMIT - 100, &LINES[..3])]);
    let mut all = LINES.to_vec();
    all.push("let hand_written = by_the_user();");
    all.push("let another_hand_line = by_the_user();");
    let got = link_sessions(std::slice::from_ref(&s), &facts(&all));
    assert_eq!(
        (got[0].confidence, got[0].matched, got[0].total),
        (SessionConfidence::Partial, 3, 6)
    );
}

#[test]
fn a_session_that_edited_the_file_in_time_without_matching_lines_is_time_only() {
    let s = session(
        "a",
        vec![edit("/w/repo/src/a.rs", COMMIT - 100, &["totally different text here"])],
    );
    assert_eq!(confidence(&[s], &facts(&LINES)), [("a".to_owned(), SessionConfidence::TimeOnly)]);
}

#[test]
fn sessions_that_touched_nothing_of_the_commit_are_not_listed() {
    let elsewhere = session("a", vec![edit("/w/repo/src/other.rs", COMMIT - 100, &LINES)]);
    let outside = session("b", vec![edit("/elsewhere/src/a.rs", COMMIT - 100, &LINES)]);
    let too_old = session(
        "c",
        vec![edit("/w/repo/src/a.rs", COMMIT - 90_000, &["unrelated text line here"])],
    );
    assert_eq!(confidence(&[elsewhere, outside, too_old], &facts(&LINES)).len(), 0);
}

#[test]
fn an_edit_after_the_commit_cannot_have_produced_it() {
    let s = session("a", vec![edit("/w/repo/src/a.rs", COMMIT + 5000, &LINES)]);
    assert_eq!(confidence(&[s], &facts(&LINES)).len(), 0);
}

#[test]
fn a_worktree_path_counts_as_the_repository() {
    let mut f = facts(&LINES);
    f.dirs.push("/w/repo/.wt/feature".to_owned());
    let s = session("a", vec![edit("/w/repo/.wt/feature/src/a.rs", COMMIT - 100, &LINES)]);
    assert_eq!(confidence(&[s], &f), [("a".to_owned(), SessionConfidence::Exact)]);
}

#[test]
fn a_windows_path_is_read_against_a_verbatim_folder_without_regard_to_case() {
    let mut f = facts(&LINES);
    f.dirs = vec!["\\\\?\\C:\\Users\\Me\\repo".to_owned()];
    for path in ["C:\\Users\\Me\\repo\\src\\a.rs", "c:\\users\\me\\repo/src/a.rs"] {
        let s = session("a", vec![edit(path, COMMIT - 100, &LINES)]);
        assert_eq!(confidence(&[s], &f), [("a".to_owned(), SessionConfidence::Exact)], "{path}");
    }
}

#[test]
fn a_unix_path_differing_only_in_case_is_another_folder() {
    let s = session("a", vec![edit("/W/Repo/src/a.rs", COMMIT - 100, &LINES)]);
    assert_eq!(link_sessions(&[s], &facts(&LINES)).len(), 0);
}

#[test]
fn the_best_link_comes_first_and_the_list_is_capped() {
    let weak = session(
        "weak",
        vec![edit("/w/repo/src/a.rs", COMMIT - 100, &["unrelated text line here"])],
    );
    let strong = session("strong", vec![edit("/w/repo/src/a.rs", COMMIT - 100, &LINES)]);
    let got = confidence(&[weak, strong], &facts(&LINES));
    assert_eq!(got[0], ("strong".to_owned(), SessionConfidence::Exact));
    assert_eq!(got[1].1, SessionConfidence::TimeOnly);
    let many: Vec<Session> = (0..9)
        .map(|n| session(&format!("s{n}"), vec![edit("/w/repo/src/a.rs", COMMIT - 100, &LINES)]))
        .collect();
    assert_eq!(link_sessions(&many, &facts(&LINES)).len(), 5);
}

#[test]
fn facts_from_a_real_commit_hold_its_added_lines_only() {
    let tmp = tempfile::tempdir().expect("tmp");
    let body = LINES.join("\n") + "\n}\n";
    let f = Fixture::init(tmp.path())
        .at("2026-11-19T23:00:00Z")
        .write("src/a.rs", "let old_line_kept = 1_000_000;\n")
        .commit("one")
        .at("2026-11-19T23:30:00Z")
        .write("src/a.rs", &format!("let old_line_kept = 1_000_000;\n{body}"))
        .write("src/gone.rs", "let deleted_soon = 2_000_000;\n")
        .commit("two");
    let repo = Repo::discover(f.path()).expect("open");
    let id = repo.resolve("HEAD").expect("head");
    let detail = repo.commit(&id).expect("commit");
    let facts =
        CommitFacts::from_detail(&detail, Some(1), &[f.path().to_string_lossy().into_owned()]);
    let a = facts.files.iter().find(|x| x.path == "src/a.rs").expect("a.rs");
    let mut want = hashes(&LINES);
    want.sort_unstable();
    assert_eq!(a.hashes, want, "the old line and `}}` are not added lines worth matching");
    assert_eq!(facts.time, detail.summary.committer.time);
}
