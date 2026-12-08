use std::io::Cursor;

use gitterrace_testkit::transcripts::{SESSION, edit, user, write_file};

use super::{Limits, Session, is_session_id, line_hash, parse_ts, read_session};

const CWD: &str = "/work/repo";

fn read(lines: &[String], limits: &Limits) -> Option<Session> {
    let text = lines.join("\n");
    read_session(Cursor::new(text.into_bytes()), limits).expect("read")
}

fn ts(n: u32) -> String {
    format!("2026-11-19T23:{n:02}:07.795Z")
}

#[test]
fn a_session_gets_its_span_prompt_count_and_first_prompt() {
    let lines = [
        user(SESSION, CWD, "main", &ts(5), "Add a retry to the fetch loop"),
        user(SESSION, CWD, "main", &ts(9), "now the tests"),
    ];
    let s = read(&lines, &Limits::default()).expect("session");
    assert_eq!((s.id.as_str(), s.cwd.as_str(), s.branch.as_str()), (SESSION, CWD, "main"));
    assert_eq!(s.prompts, 2);
    assert_eq!(s.first_prompt, "Add a retry to the fetch loop");
    assert_eq!(s.end - s.start, 240);
}

#[test]
fn an_edit_keeps_path_time_and_hashes_of_long_lines_only() {
    let new = "fn retry() {\n    attempt(3)\n}\nlet answer = compute_answer();";
    let lines = [edit(SESSION, CWD, "main", &ts(6), "/work/repo/src/a.rs", new)];
    let s = read(&lines, &Limits::default()).expect("session");
    let e = &s.edits[0];
    assert_eq!(e.path, "/work/repo/src/a.rs");
    assert_eq!(e.offset, 0);
    let want: Vec<u64> = ["fn retry() {", "let answer = compute_answer();"]
        .iter()
        .filter_map(|l| line_hash(l))
        .collect();
    assert_eq!(e.hashes, want, "`}}` and a short call are not hashed");
}

#[test]
fn a_write_tool_counts_as_an_edit() {
    let lines =
        [write_file(SESSION, CWD, "main", &ts(6), "/work/repo/b.rs", "let value = 42_000;")];
    assert_eq!(read(&lines, &Limits::default()).expect("session").edits.len(), 1);
}

#[test]
fn unknown_records_and_garbage_are_skipped_not_fatal() {
    let lines = [
        r#"{"type":"queue-operation","operation":"enqueue"}"#.to_owned(),
        "not json at all".to_owned(),
        r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"x"}]}}"#
            .to_owned(),
        user(SESSION, CWD, "main", &ts(1), "hello there"),
        r#"{"type":"user","sessionId":"0b09390d-f2f7-4aa1-a5fa-2e5d656eb867","message":{"con"#
            .to_owned(),
    ];
    let s = read(&lines, &Limits::default()).expect("session");
    assert_eq!(s.prompts, 1, "a tool result and a truncated last line are no prompts");
}

#[test]
fn records_of_another_session_in_the_file_are_not_counted() {
    let other = "11111111-2222-3333-4444-555555555555";
    let lines = [
        user(SESSION, CWD, "main", &ts(1), "mine"),
        user(other, CWD, "main", &ts(30), "someone else's"),
    ];
    let s = read(&lines, &Limits::default()).expect("session");
    assert_eq!((s.prompts, s.end - s.start), (1, 0));
}

#[test]
fn a_file_without_a_valid_session_id_is_no_session() {
    let lines = [user("../../etc/passwd", CWD, "main", &ts(1), "hi")];
    assert!(read(&lines, &Limits::default()).is_none());
    assert!(!is_session_id("0b09390d-f2f7-4aa1-a5fa-2e5d656eb86;"));
    assert!(is_session_id(SESSION));
}

#[test]
fn an_overlong_line_is_skipped_and_counted() {
    let big = user(SESSION, CWD, "main", &ts(2), &"x".repeat(5000));
    let lines = [user(SESSION, CWD, "main", &ts(1), "first"), big];
    let limits = Limits { max_line: 1000, ..Limits::default() };
    let s = read(&lines, &limits).expect("session");
    assert_eq!((s.prompts, s.too_long), (1, 1));
}

#[test]
fn edits_past_the_cap_are_counted_not_kept() {
    let one = edit(SESSION, CWD, "main", &ts(3), "/work/repo/a.rs", "let value = 1_000_000;");
    let lines = [one.clone(), one.clone(), one];
    let s = read(&lines, &Limits { max_edits: 2, ..Limits::default() }).expect("session");
    assert_eq!((s.edits.len(), s.omitted_edits), (2, 1));
}

#[test]
fn a_secret_in_the_first_prompt_never_reaches_the_snippet() {
    let lines = [user(SESSION, CWD, "main", &ts(1), "use sk-abcdefghijklmnopqrstuv please")];
    assert_eq!(read(&lines, &Limits::default()).expect("session").first_prompt, "[redacted]");
}

#[test]
fn timestamps_parse_as_utc_seconds() {
    assert_eq!(parse_ts("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_ts("2000-03-01T00:00:00.5Z"), Some(951_868_800));
    assert_eq!(parse_ts("2026-13-01T00:00:00Z"), None);
    assert_eq!(parse_ts("yesterday"), None);
}
