//! The agent sessions row of a commit page and its endpoint, against a fixture repository and a
//! fixture transcripts folder. Nothing outside the temp folders is read.

use std::path::{Path, PathBuf};

use gitterrace_agents::{encode_cwd, touches};
use gitterrace_config::Config;
use gitterrace_testkit::transcripts::{SESSION, Transcripts, edit, user};
use gitterrace_testkit::{Fixture, get};

use crate::app::Env;

const BODY: &str = "let first = compute_first();\nlet second = compute_second();\n";

fn server(root: &Path, config: Config) -> (axum::Router, PathBuf) {
    let repo = root.join("r");
    let _ = Fixture::init(&repo)
        .at("2026-11-19T23:30:00Z")
        .write("src/a.rs", BODY)
        .commit("feat: add a");
    let router = crate::build_server(vec![repo.clone()], None, None, &Env::new(config), None, None)
        .expect("router")
        .0;
    (router, repo)
}

fn config(roots: &Path, extra: &str) -> Config {
    let text =
        format!("{extra}[agents]\nenabled = true\nroots = [{:?}]\n", roots.to_string_lossy());
    gitterrace_config::parse(&text).expect("parse").config
}

fn transcript(t: &Transcripts, repo: &Path) {
    let cwd = repo.canonicalize().expect("canonical");
    let cwd_text = cwd.to_string_lossy().into_owned();
    let file = cwd.join("src/a.rs").to_string_lossy().into_owned();
    let lines = [
        user(SESSION, &cwd_text, "main", "2026-11-19T23:10:00.000Z", "Write the a module"),
        edit(SESSION, &cwd_text, "main", "2026-11-19T23:20:00.000Z", &file, BODY),
    ];
    t.write(&encode_cwd(&cwd), SESSION, &lines);
}

#[tokio::test(flavor = "multi_thread")]
async fn off_by_default_the_page_has_no_row_and_nothing_is_opened() {
    let tmp = tempfile::tempdir().expect("tmp");
    let t = Transcripts::new();
    let off = gitterrace_config::parse(&format!(
        "[agents]\nroots = [{:?}]\n",
        t.root().to_string_lossy()
    ))
    .expect("parse")
    .config;
    let (app, repo) = server(tmp.path(), off);
    transcript(&t, &repo);
    let (s, page) = get(&app, "/r/r/commit/HEAD").await;
    assert_eq!(s, 200);
    assert!(!page.contains("gt-sessions") && !page.contains("sessions.js"), "{page}");
    let (s, _) = get(&app, "/r/r/api/v1/commits/HEAD/sessions").await;
    assert_eq!(s, 404);
    assert_eq!(touches(t.root()), 0, "starting, rendering and asking opened nothing");
}

#[tokio::test(flavor = "multi_thread")]
async fn enabled_the_page_asks_and_the_endpoint_answers_with_the_session() {
    let tmp = tempfile::tempdir().expect("tmp");
    let t = Transcripts::new();
    let (app, repo) = server(tmp.path(), config(t.root(), ""));
    transcript(&t, &repo);
    let (s, page) = get(&app, "/r/r/commit/HEAD").await;
    assert_eq!(s, 200);
    assert!(page.contains("id=\"gt-sessions\"") && page.contains("sessions.js"), "{page}");
    assert!(!page.contains("Write the a module"), "no transcript text is in the page");
    assert_eq!(touches(t.root()), 0, "rendering the page reads no transcript");
    let (s, body) = get(&app, "/r/r/api/v1/commits/HEAD/sessions").await;
    assert_eq!(s, 200, "{body}");
    assert!(body.contains(SESSION) && body.contains("\"confidence\":\"exact\""), "{body}");
    assert!(body.contains(&format!("claude --resume {SESSION}")), "{body}");
    assert!(touches(t.root()) > 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_public_server_has_no_row_and_no_endpoint_even_when_enabled() {
    let tmp = tempfile::tempdir().expect("tmp");
    let t = Transcripts::new();
    let (app, repo) = server(tmp.path(), config(t.root(), "[server]\nis_public = true\n"));
    transcript(&t, &repo);
    let (s, page) = get(&app, "/r/r/commit/HEAD").await;
    assert_eq!(s, 200);
    assert!(!page.contains("gt-sessions") && !page.contains("sessions.js"));
    let (s, _) = get(&app, "/r/r/api/v1/commits/HEAD/sessions").await;
    assert_eq!(s, 404);
    assert_eq!(touches(t.root()), 0);
}

/// The script shows a prompt as text: markup in a snippet must never be parsed.
#[test]
fn the_script_never_parses_server_text_as_markup() {
    let js = include_str!("../static/sessions.js");
    for banned in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "document.write",
        "eval(",
        "setAttribute(\"on",
    ] {
        assert!(!js.contains(banned), "sessions.js uses {banned}");
    }
}
