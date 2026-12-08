//! The sessions answer against a fixture repository and fixture transcripts. A transcript root
//! is a temp folder: no real agent folder is ever read.

use std::path::Path;

use gitterrace_agents::{encode_cwd, touches};
use gitterrace_testkit::Fixture;
use gitterrace_testkit::transcripts::{SESSION, Transcripts, edit, user};
use gitterrace_types::api::SessionConfidence;

use crate::{ApiError, ApiState};

const BODY: &str =
    "let first = compute_first();\nlet second = compute_second();\nlet third = compute_third();\n";

fn repo(dir: &Path) -> ApiState {
    let _ = Fixture::init(dir)
        .at("2026-11-19T22:00:00Z")
        .write("README.md", "hello\n")
        .commit("chore: start")
        .at("2026-11-19T23:30:00Z")
        .write("src/a.rs", BODY)
        .commit("feat: add a");
    let s = ApiState::open(dir).expect("open");
    s.refresh_index().expect("index");
    s
}

fn on(root: &Path) -> gitterrace_config::Config {
    let text = format!("[agents]\nenabled = true\nroots = [{:?}]\n", root.to_string_lossy());
    gitterrace_config::parse(&text).expect("parse").config
}

fn transcript(t: &Transcripts, s: &ApiState, prompt: &str) {
    let cwd = s.repo.root();
    let cwd_text = cwd.to_string_lossy().into_owned();
    let file = cwd.join("src/a.rs").to_string_lossy().into_owned();
    let lines = [
        user(SESSION, &cwd_text, "main", "2026-11-19T23:10:00.000Z", prompt),
        edit(SESSION, &cwd_text, "main", "2026-11-19T23:20:00.000Z", &file, BODY),
    ];
    t.write(&encode_cwd(&cwd), SESSION, &lines);
}

#[test]
fn a_commit_is_linked_to_the_session_that_wrote_its_lines() {
    let d = tempfile::tempdir().expect("tmp");
    let s = repo(d.path());
    let t = Transcripts::new();
    transcript(&t, &s, "Add the a module");
    s.reconfigure(&on(t.root()));

    let got = s.commit_sessions("HEAD").expect("sessions");
    assert_eq!(got.sessions.len(), 1);
    let link = &got.sessions[0];
    assert_eq!((link.id.as_str(), link.confidence), (SESSION, SessionConfidence::Exact));
    assert_eq!((link.matched_lines, link.commit_lines), (3, 3));
    assert_eq!(link.first_prompt, "Add the a module");
    assert_eq!(link.resume, format!("claude --resume {SESSION}"));
    assert_eq!(got.commit, s.repo.resolve("HEAD").expect("head"));

    let first = s.commit_sessions("HEAD~1").expect("sessions");
    assert_eq!(first.sessions.len(), 0, "the first commit touched none of its edits");
}

#[test]
fn off_by_default_nothing_is_listed_or_opened() {
    let d = tempfile::tempdir().expect("tmp");
    let s = repo(d.path());
    let t = Transcripts::new();
    transcript(&t, &s, "prompt");
    // The roots are known to the config but the feature is off: the state holds none.
    let off = gitterrace_config::parse(&format!(
        "[agents]\nroots = [{:?}]\n",
        t.root().to_string_lossy()
    ))
    .expect("parse")
    .config;
    s.reconfigure(&off);
    let e = s.commit_sessions("HEAD").expect_err("off");
    assert!(matches!(e, ApiError::BadRequest(_)), "{e}");
    assert_eq!(touches(t.root()), 0);
}

#[test]
fn a_public_server_never_reads_even_when_the_file_enables_it() {
    let d = tempfile::tempdir().expect("tmp");
    let s = repo(d.path());
    let t = Transcripts::new();
    transcript(&t, &s, "prompt");
    let text = format!(
        "[server]\nis_public = true\n[agents]\nenabled = true\nroots = [{:?}]\n",
        t.root().to_string_lossy()
    );
    s.reconfigure(&gitterrace_config::parse(&text).expect("parse").config);
    assert!(s.commit_sessions("HEAD").is_err());
    let committed = s.clone().committed_only();
    s.reconfigure(&on(t.root()));
    assert!(matches!(committed.commit_sessions("HEAD"), Err(ApiError::Forbidden(_))));
    assert_eq!(touches(t.root()), 0);
}

#[test]
fn switching_the_feature_off_removes_the_sidecar() {
    let d = tempfile::tempdir().expect("tmp");
    let s = repo(d.path());
    let t = Transcripts::new();
    transcript(&t, &s, "prompt");
    s.reconfigure(&on(t.root()));
    s.commit_sessions("HEAD").expect("sessions");
    assert!(s.index.dir().join("sessions").exists());
    s.reconfigure(&gitterrace_config::Config::default());
    assert!(!s.index.dir().join("sessions").exists());
}

#[test]
fn another_projects_transcripts_are_never_listed() {
    let d = tempfile::tempdir().expect("tmp");
    let s = repo(d.path());
    let t = Transcripts::new();
    let lines = [user(SESSION, "/elsewhere", "main", "2026-11-19T23:10:00.000Z", "other project")];
    t.write(&encode_cwd(Path::new("/elsewhere")), SESSION, &lines);
    s.reconfigure(&on(t.root()));
    assert_eq!(s.commit_sessions("HEAD").expect("sessions").sessions.len(), 0);
}
