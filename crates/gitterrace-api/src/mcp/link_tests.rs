use gitterrace_config::{Config, parse};
use gitterrace_testkit::git;

use super::McpServer;
use super::tests::{entry, fixture, text};

/// Two repositories, `alpha` holding a ten line file, and the permalink payload v1 would carry
/// for its lines 3 to 5, built by the same function the payload uses.
fn linked(config: &str) -> (tempfile::TempDir, McpServer, String, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = fixture(dir.path(), "alpha", "feat: alpha one");
    let b = fixture(dir.path(), "beta", "feat: beta one");
    let body: String = (1..=10).map(|n| ["line ", &n.to_string(), "\n"].concat()).collect();
    std::fs::write(a.join("a.txt"), body).expect("write");
    git(&a, &["add", "."]);
    git(&a, &["commit", "-q", "-m", "feat: ten lines"]);
    let id =
        |p: &std::path::Path| gitterrace_git::Repo::discover(p).expect("repo").id().expect("id");
    let (alpha, beta) = (id(&a), id(&b));
    let sha = gitterrace_git::Repo::discover(&a).expect("repo").resolve("HEAD").expect("head");
    let lines = gitterrace_actions::Lines { start: 3, end: 5 };
    let link = gitterrace_actions::styled(
        gitterrace_types::LinkStyle::Gitterrace,
        "",
        Some(&alpha),
        "alpha",
        &sha,
        Some("a.txt"),
        Some(lines),
    );
    let cfg: Config = parse(config).expect("parse").config;
    let list = vec![entry("alpha", a), entry("beta", b)];
    let server = McpServer::over("test scope", list).with_config(&cfg);
    (dir, server, link, beta)
}

async fn resolve(
    s: &McpServer,
    url: &str,
    repo: Option<&str>,
    ctx: Option<usize>,
) -> rmcp::model::CallToolResult {
    let a = super::PermalinkArgs {
        repo: repo.map(str::to_owned),
        url: url.to_owned(),
        context_lines: ctx,
    };
    s.resolve_permalink(rmcp::handler::server::wrapper::Parameters(a)).await.expect("result")
}

#[tokio::test]
async fn a_payload_permalink_resolves_to_the_lines_it_names() {
    let (_d, s, link, _) = linked("");
    let res = resolve(&s, &link, None, None).await;
    assert_ne!(res.is_error, Some(true), "{}", text(&res));
    let v: serde_json::Value = serde_json::from_str(&text(&res)).expect("json");
    assert_eq!(v["text"], "line 3\nline 4\nline 5");
    assert_eq!(v["path"], "a.txt");
    assert_eq!(v["lines"], serde_json::json!({ "start": 3, "end": 5 }));
    assert_eq!(v["truncated"], false);
    assert_eq!(v["anchor"]["status"], "untouched");
    let ctx = resolve(&s, &link, Some("alpha"), Some(1)).await;
    let v: serde_json::Value = serde_json::from_str(&text(&ctx)).expect("json");
    assert_eq!(v["text"], "line 2\nline 3\nline 4\nline 5\nline 6");
}

#[tokio::test]
async fn a_link_to_another_repository_is_refused() {
    let (_d, s, link, beta) = linked("");
    let foreign = link.replacen(&link["gitterrace://".len()..][..12], &beta, 1);
    // Beta is in scope but has no such commit: nothing of alpha is read through it.
    let res = resolve(&s, &foreign, None, None).await;
    assert_eq!(res.is_error, Some(true), "{}", text(&res));
    assert!(!text(&res).contains("line 3"), "{}", text(&res));
    // Naming alpha for a link that carries beta's id is refused outright.
    let res = resolve(&s, &foreign, Some("alpha"), None).await;
    assert_eq!(res.is_error, Some(true), "{}", text(&res));
    assert!(text(&res).contains("not alpha"), "{}", text(&res));
    // An id in no repository in scope.
    let unknown = link.replacen(&link["gitterrace://".len()..][..12], "000000000000", 1);
    let res = resolve(&s, &unknown, None, None).await;
    assert!(text(&res).contains("not in scope"), "{}", text(&res));
}

#[tokio::test]
async fn a_link_that_climbs_out_of_the_base_is_refused() {
    let (_d, s, link, _) = linked("");
    let up = link.replace("/a.txt", "/../../etc/passwd");
    for bad in [up, "file:///etc/passwd".to_owned()] {
        let res = resolve(&s, &bad, None, None).await;
        assert_eq!(res.is_error, Some(true), "{bad}: {}", text(&res));
        assert!(text(&res).contains("not a gitterrace permalink"), "{bad}: {}", text(&res));
    }
    let res = resolve(&s, &link, None, Some(51)).await;
    assert_eq!(res.is_error, Some(true), "{}", text(&res));
}

#[tokio::test]
async fn a_range_over_the_blob_cap_is_cut_and_says_so() {
    let (_d, s, link, _) = linked("[api]\nblob_lines = 2\n");
    let res = resolve(&s, &link, None, None).await;
    let v: serde_json::Value = serde_json::from_str(&text(&res)).expect("json");
    assert_eq!(v["text"], "line 3\nline 4");
    assert_eq!(v["lines"], serde_json::json!({ "start": 3, "end": 4 }));
    assert_eq!(v["truncated"], true);
}

#[tokio::test]
async fn the_file_resource_reads_the_same_text_and_a_foreign_one_is_refused() {
    let (_d, s, link, _) = linked("");
    let got = s.resource_read(&link).await.expect("read");
    let rmcp::model::ResourceContents::TextResourceContents { text, .. } = &got.contents[0] else {
        panic!("a text resource");
    };
    assert_eq!(text, "line 3\nline 4\nline 5");
    let gone = link.replacen(&link["gitterrace://".len()..][..12], "000000000000", 1);
    assert!(s.resource_read(&gone).await.is_err());
    assert!(s.resource_read("gitterrace://x/../y").await.is_err());
    assert!(s.resource_read("file:///etc/passwd").await.is_err());
    let list = s.resource_list().await;
    assert_eq!(list.resources.len(), 4, "an overview and a basket per repository");
    assert_eq!(s.resource_templates().resource_templates.len(), 1);
}

#[tokio::test]
async fn mcp_resources_off_lists_and_reads_nothing_and_resolve_is_refused() {
    let (_d, s, link, _) = linked("[features]\nmcp_resources_enabled = false\n");
    assert_eq!(s.resource_list().await.resources.len(), 0);
    assert_eq!(s.resource_templates().resource_templates.len(), 0);
    assert!(s.resource_read(&link).await.is_err());
    let res = resolve(&s, &link, None, None).await;
    assert_eq!(res.is_error, Some(true), "{}", text(&res));
}

#[tokio::test]
async fn a_public_server_lists_no_basket_resource_and_refuses_to_read_one() {
    // The API is asked for, so the overview stays: only the local-only basket goes.
    let (_d, s, link, _) = linked("[server]\nis_public = true\n[features]\napi_enabled = true\n");
    let list = s.resource_list().await;
    assert_eq!(list.resources.len(), 2, "an overview per repository and no basket");
    let id = &link["gitterrace://".len()..][..12];
    let basket = format!("gitterrace://{id}/findings");
    assert!(s.resource_read(&basket).await.is_err(), "the basket is local only");
}

/// `alpha` and `copy`, a clone of it with one commit of its own: one repository id, two heads.
/// Returns the id and that commit.
fn cloned() -> (tempfile::TempDir, McpServer, String, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = fixture(dir.path(), "alpha", "feat: alpha one");
    git(dir.path(), &["clone", "-q", "alpha", "copy"]);
    let c = dir.path().join("copy");
    std::fs::write(c.join("b.txt"), "only here\n").expect("write");
    git(&c, &["add", "."]);
    git(&c, &["commit", "-q", "-m", "feat: only in the copy"]);
    let open = |p: &std::path::Path| gitterrace_git::Repo::discover(p).expect("repo");
    let id = open(&a).id().expect("id");
    assert_eq!(open(&c).id().as_deref(), Some(id.as_str()), "clones share the id");
    let sha = open(&c).resolve("HEAD").expect("head");
    let cfg: Config = parse("").expect("parse").config;
    let list = vec![entry("alpha", a), entry("copy", c)];
    (dir, McpServer::over("test scope", list).with_config(&cfg), id, sha)
}

fn resource_text(got: &rmcp::model::ReadResourceResult) -> &str {
    let rmcp::model::ResourceContents::TextResourceContents { text, .. } = &got.contents[0] else {
        panic!("a text resource");
    };
    text
}

#[tokio::test]
async fn a_commit_only_a_later_clone_holds_is_read_from_that_clone() {
    let (_d, s, id, sha) = cloned();
    let link = format!("gitterrace://{id}/{sha}/b.txt");
    let res = resolve(&s, &link, None, None).await;
    assert_ne!(res.is_error, Some(true), "{}", text(&res));
    let v: serde_json::Value = serde_json::from_str(&text(&res)).expect("json");
    assert_eq!(v["text"], "only here");
    assert_eq!(v["commit"], sha.as_str());
    let got = s.resource_read(&link).await.expect("read");
    assert_eq!(resource_text(&got), "only here");
    // Naming the clone without the commit is the caller's choice: it answers for itself.
    let res = resolve(&s, &link, Some("alpha"), None).await;
    assert_eq!(res.is_error, Some(true), "{}", text(&res));
}

#[tokio::test]
async fn clones_of_one_repository_list_and_read_their_own_overview_and_basket() {
    let (_d, s, id, sha) = cloned();
    let mut uris: Vec<String> =
        s.resource_list().await.resources.iter().map(|r| r.uri.clone()).collect();
    uris.sort();
    let want = [
        format!("gitterrace://{id}#alpha"),
        format!("gitterrace://{id}#copy"),
        format!("gitterrace://{id}/findings#alpha"),
        format!("gitterrace://{id}/findings#copy"),
    ];
    assert_eq!(uris, want, "one URI per clone, none listed twice");
    let head = |got: &rmcp::model::ReadResourceResult| {
        let v: serde_json::Value = serde_json::from_str(resource_text(got)).expect("json");
        v["head"].as_str().expect("head").to_owned()
    };
    let copy = s.resource_read(&want[1]).await.expect("copy");
    assert_eq!(head(&copy), sha);
    let alpha = s.resource_read(&want[0]).await.expect("alpha");
    assert_ne!(head(&alpha), sha, "alpha answers with its own head");
    for uri in &want[2..] {
        s.resource_read(uri).await.expect("basket");
    }
    // Without a name neither clone is guessed, and a name outside the table is refused.
    let bare = s.resource_read(&format!("gitterrace://{id}")).await.expect_err("ambiguous");
    assert!(bare.message.contains("alpha, copy"), "{}", bare.message);
    assert!(s.resource_read(&format!("gitterrace://{id}/findings")).await.is_err());
    assert!(s.resource_read(&format!("gitterrace://{id}#gamma")).await.is_err());
}

#[tokio::test]
async fn a_clone_named_in_a_uri_must_carry_the_id() {
    let (_d, s, link, beta) = linked("");
    let alpha = &link["gitterrace://".len()..][..12];
    // One clone per id: the plain URI still reads, and so does the named one.
    assert!(s.resource_read(&format!("gitterrace://{alpha}")).await.is_ok());
    assert!(s.resource_read(&format!("gitterrace://{alpha}#alpha")).await.is_ok());
    let crossed = s.resource_read(&format!("gitterrace://{beta}#alpha")).await.expect_err("no");
    assert!(crossed.message.contains("not alpha"), "{}", crossed.message);
}
