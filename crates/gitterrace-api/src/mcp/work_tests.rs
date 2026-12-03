use gitterrace_testkit::{Fixture, git};

use super::McpServer;
use super::tests::{call, server, text};
use crate::ApiState;

/// The continue prompt is listed, names the tools it sends the agent to and quotes notes as data.
#[test]
fn the_continue_prompt_names_work_state_and_marks_notes_untrusted() {
    let listed = McpServer::prompt_router().list_all();
    assert!(listed.iter().any(|p| p.name == "continue_work"));
    let text = crate::mcp::prompts::continue_text(&crate::mcp::prompts::ContinueArgs {
        repo: Some("al`pha".into()),
        since: Some("2h".into()),
    });
    for part in ["work_state", "worktree_diff", "resolve_permalink", "untrusted", "`alpha`", "`2h`"]
    {
        assert!(text.contains(part), "{part}");
    }
}

/// `work_state` lists the dirty file, the checkpoint delta, the finding and the commits, and the
/// tool is declared read-only.
#[tokio::test]
async fn work_state_lists_the_dirty_tree_the_checkpoint_the_finding_and_the_commits() {
    use gitterrace_types::api::NewFinding;

    let (d, s) = server("");
    let state = ApiState::open(d.path()).expect("open");
    state.checkpoint_create("start", false).expect("checkpoint");
    std::fs::write(d.path().join("b.txt"), "one\ntwo\n").expect("write");
    let new = NewFinding {
        kind: "file".into(),
        lines: None,
        note: "check b".into(),
        path: Some("a.txt".into()),
        query: None,
        rev: "HEAD".into(),
        sha: None,
    };
    state.finding_add(&new).expect("add");
    let args: super::WorkStateArgs = serde_json::from_value(serde_json::json!({})).expect("args");
    let v = call(s.work_state(rmcp::handler::server::wrapper::Parameters(args)).await);
    assert!(v["head"].is_string());
    assert_eq!(v["branch"], "main");
    assert_eq!(v["recent"].as_array().map(Vec::len), Some(1));
    let files = v["since"]["files"].as_array().expect("files");
    let paths: Vec<&str> = files.iter().filter_map(|f| f["path"].as_str()).collect();
    assert!(paths.contains(&"b.txt"), "{paths:?}");
    assert_eq!(v["worktree"]["files_omitted"], false);
    assert_eq!(v["findings_total"], 1);
    assert_eq!(v["findings"][0]["note"], "check b");
    assert_eq!(v["findings"][0]["n"], 1);
    assert!(v["next"].as_array().is_some_and(|n| !n.is_empty()));
    let tool = McpServer::tool_docs().into_iter().find(|t| t.name == "work_state").expect("tool");
    assert!(tool.read_only && tool.description.contains("untrusted"));
}

/// A repository with nothing uncommitted and no checkpoint answers empty lists, not an error.
#[tokio::test]
async fn work_state_of_a_clean_repository_has_empty_sections() {
    let (_d, s) = server("");
    let args: super::WorkStateArgs = serde_json::from_value(serde_json::json!({})).expect("args");
    let v = call(s.work_state(rmcp::handler::server::wrapper::Parameters(args)).await);
    assert_eq!(v["worktree"]["files_total"], 0);
    assert!(v["since"].is_null());
    assert_eq!(v["findings_total"], 0);
}

/// The tool is refused with the working tree switch off, like the reads it composes.
#[tokio::test]
async fn work_state_is_refused_when_the_working_tree_is_off() {
    let (_d, s) = server("[features]\nworktree_enabled = false\n");
    let args: super::WorkStateArgs = serde_json::from_value(serde_json::json!({})).expect("args");
    let res = s.work_state(rmcp::handler::server::wrapper::Parameters(args)).await.expect("result");
    assert_eq!(res.is_error, Some(true), "{}", text(&res));
}

/// A public handle refuses the tool and the answer holds nothing of the working tree.
#[tokio::test]
async fn work_state_is_refused_on_a_public_server() {
    let (d, _) = server("");
    std::fs::write(d.path().join("a.txt"), "secret\n").expect("write");
    let public = McpServer::new(ApiState::open(d.path()).expect("open").committed_only());
    let args: super::WorkStateArgs = serde_json::from_value(serde_json::json!({})).expect("args");
    let res = public.work_state(rmcp::handler::server::wrapper::Parameters(args)).await.expect("r");
    assert_eq!(res.is_error, Some(true), "{}", text(&res));
    assert!(!text(&res).contains("secret"));
}

/// Guard class: what the comparison with a checkpoint knows it could not compare reaches the
/// `work_state` answer, as it reaches `worktree_diff` and `review_plan`. A complete comparison
/// raises none of the four.
#[tokio::test]
async fn work_state_says_when_the_checkpoint_comparison_is_incomplete() {
    use gitterrace_git::SnapFile;
    use rmcp::handler::server::wrapper::Parameters;

    let dir = tempfile::tempdir().expect("tempdir");
    let p = dir.path();
    let _ = Fixture::init(p).write("a.txt", "one\n").write("b.txt", "b\n").commit("feat: first");
    let head = git(p, &["rev-parse", "HEAD"]).trim().to_owned();
    let state = ApiState::open(p).expect("open");
    state.refresh_index().expect("index");
    let s = McpServer::new(state.clone());
    let add = |files: Vec<SnapFile>, head: &str, files_omitted: bool| {
        let snap = gitterrace_git::Snapshot { files, files_omitted };
        state.index.checkpoint_add_report(&snap, head, false, "", 1 << 20, 1).expect("add").id
    };
    let since = |id: String| {
        let args = serde_json::from_value(serde_json::json!({ "since": id })).expect("args");
        s.work_state(Parameters(args))
    };
    std::fs::write(p.join("a.txt"), "one\ntwo\n").expect("write");
    std::fs::write(p.join("b.txt"), "b9\n").expect("write");

    let whole = call(since(add(Vec::new(), &head, false)).await);
    let paths: Vec<&str> = whole["since"]["files"]
        .as_array()
        .expect("files")
        .iter()
        .filter_map(|f| f["path"].as_str())
        .collect();
    assert_eq!(paths, ["a.txt", "b.txt"]);
    for flag in ["baseline_missing", "files_omitted", "history_unreadable"] {
        assert_eq!(whole["since"][flag], false, "{flag}");
    }
    assert_eq!(whole["since"]["content_gone"], serde_json::json!([]));

    let lost = call(since(add(Vec::new(), &"ab".repeat(20), false)).await);
    assert_eq!(lost["since"]["baseline_missing"], true);

    let copy = |path: &str, was: &[u8], text: Option<Vec<u8>>| SnapFile {
        path: path.to_owned(),
        hash: gitterrace_git::content_id(was),
        text,
    };
    let gone = call(since(add(vec![copy("b.txt", b"b8\n", None)], &head, false)).await);
    assert_eq!(gone["since"]["content_gone"], serde_json::json!(["b.txt"]));
    assert_eq!(gone["since"]["baseline_missing"], false);

    let kept = copy("a.txt", b"one\n", Some(b"one\n".to_vec()));
    let cut = call(since(add(vec![kept], &head, true)).await);
    assert_eq!(cut["since"]["files_omitted"], true);

    let prompt = crate::mcp::prompts::continue_text(&crate::mcp::prompts::ContinueArgs {
        repo: None,
        since: None,
    });
    let answered = whole["since"].as_object().expect("since");
    for field in ["baseline_missing", "content_gone", "files_omitted", "history_unreadable"] {
        assert!(answered.contains_key(field), "the answer holds `{field}`");
        assert!(prompt.contains(&format!("`{field}`")), "the prompt names `{field}`");
    }
}
