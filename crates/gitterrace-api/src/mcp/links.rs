//! Permalinks over MCP: the `resolve_permalink` tool and the `gitterrace://` resources.
//!
//! A link names a repository by its id, never by a path. The id is looked up among the
//! repositories in scope (the table fixed at start), so a link to a repository outside it is
//! refused and no part of a link is joined to a host path. Parsing is the strict
//! `gitterrace_actions::Link`, which refuses `..`, query strings and users.
//!
//! Clones of one repository share its id. A link to a commit is read from the first clone that
//! holds it, since a commit not yet pushed is in one of them only. The overview and the basket
//! differ per clone, so with several in scope each is listed and read as `...#<name>`.

use gitterrace_actions::Link;
use gitterrace_git::Repo;
use gitterrace_types::{LINK_SCHEME, is_repo_id};
use rmcp::ErrorData;
use rmcp::model::{
    ListResourceTemplatesResult, ListResourcesResult, MetaObject, ReadResourceResult, Resource,
    ResourceContents, ResourceTemplate,
};

use crate::core::ApiState;
use crate::mcp::repos::{McpRepo, Repos};
use crate::mcp::{McpServer, tool_on};

const FINDINGS: &str = "findings";

/// What a resource URI names.
enum Target {
    /// `gitterrace://<id>`: the repository overview.
    Root(String),
    /// `gitterrace://<id>/findings`: the review basket.
    Findings(String),
    /// `gitterrace://<id>/<sha>/<path>[#L..]`: a file at a commit.
    Blob(Link),
}

/// Reads a resource URI, strictly: anything else is refused, never repaired. The second value
/// is the clone an overview or basket URI names after `#`.
fn target(uri: &str) -> Result<(Target, Option<String>), String> {
    let rest = uri.strip_prefix(LINK_SCHEME).ok_or("not a gitterrace:// URI")?;
    let (head, clone) = match rest.split_once('#') {
        Some((head, name)) if plain(name) => (head, Some(name.to_owned())),
        _ => (rest, None),
    };
    if is_repo_id(head) {
        return Ok((Target::Root(head.to_owned()), clone));
    }
    match head.split_once('/') {
        Some((id, FINDINGS)) if is_repo_id(id) => Ok((Target::Findings(id.to_owned()), clone)),
        _ => Link::parse(uri).map(|l| (Target::Blob(l), None)).map_err(|e| e.to_string()),
    }
}

/// Whether a table name stands in a URI as it is, with nothing to escape.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// The clone in scope that `id` means. With `repo` named, that one, and it must carry the id: a
/// link to another repository is refused, never read from this one. Else with `sha`, the first
/// clone holding that commit. Else the only clone: two differ in what is asked, so none is
/// guessed. Blocking.
fn clone_of(
    repos: &Repos,
    id: &str,
    repo: Option<&str>,
    sha: Option<&str>,
) -> Result<McpRepo, String> {
    if let Some(n) = repo {
        let entry = repos.pick(Some(n)).map_err(|e| e.to_string())?;
        if repos.id(entry).as_deref() != Some(id) {
            return Err(format!("the link names repository {id}, not {n}"));
        }
        return Ok(entry.clone());
    }
    let mut clones = repos.readable();
    clones.retain(|e| repos.id(e).as_deref() == Some(id));
    let at = match (clones.len(), sha) {
        (0, _) => return Err(format!("repository {id} is not in scope: call list_repos")),
        (1, _) => 0,
        // No clone holds it: the first one answers that the commit is unknown.
        (_, Some(sha)) => clones.iter().position(|e| holds(e, sha)).unwrap_or(0),
        (_, None) => {
            let names: Vec<&str> = clones.iter().map(|e| e.name.as_str()).collect();
            return Err(format!(
                "repository {id} has several clones in scope: append #<name>, one of {}",
                names.join(", ")
            ));
        }
    };
    Ok(clones.swap_remove(at))
}

fn holds(entry: &McpRepo, sha: &str) -> bool {
    Repo::discover(&entry.path).is_ok_and(|r| r.resolve(sha).is_ok())
}

fn folder(entry: &McpRepo) -> Option<&str> {
    entry.path.file_name().and_then(|n| n.to_str())
}

fn json(uri: &str, v: &impl serde::Serialize) -> Result<ResourceContents, ErrorData> {
    let text =
        serde_json::to_string(v).map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    Ok(ResourceContents::text(text, uri).with_mime_type("application/json"))
}

impl McpServer {
    /// The permalink `url` and the repository in scope it points into, or why it is refused.
    pub(super) async fn link_entry(
        &self,
        url: &str,
        repo: Option<&str>,
    ) -> Result<(Link, McpRepo), String> {
        let link = Link::parse(url).map_err(|e| format!("not a gitterrace permalink: {e}"))?;
        let entry = self.entry_of(&link.id, repo, Some(&link.sha)).await?;
        Ok((link, entry))
    }

    /// [`clone_of`] off the async threads: reading an id walks history.
    async fn entry_of(
        &self,
        id: &str,
        repo: Option<&str>,
        sha: Option<&str>,
    ) -> Result<McpRepo, String> {
        let repos = self.repos.clone();
        let (id, repo, sha) = (id.to_owned(), repo.map(str::to_owned), sha.map(str::to_owned));
        tokio::task::spawn_blocking(move || clone_of(&repos, &id, repo.as_deref(), sha.as_deref()))
            .await
            .map_err(|e| e.to_string())?
    }

    pub(super) async fn resource_list(&self) -> ListResourcesResult {
        if !self.resources_on() {
            return ListResourcesResult::with_all_items(Vec::new());
        }
        let (repos, cfg) = (self.repos.clone(), self.cfg.clone());
        let rows = tokio::task::spawn_blocking(move || {
            let mut out = Vec::new();
            let found: Vec<(McpRepo, String)> = repos
                .readable()
                .into_iter()
                .filter_map(|e| repos.id(&e).map(|id| (e, id)))
                .collect();
            for (entry, id) in &found {
                let name = entry.name.clone();
                if !tool_on(&cfg, folder(entry), "repo_overview") {
                    continue;
                }
                let shared = found.iter().filter(|(_, other)| other == id).count() > 1;
                let tail = match (shared, plain(&name)) {
                    (false, _) => String::new(),
                    (true, true) => format!("#{name}"),
                    // A name that needs escaping cannot be read back, so it is not offered.
                    (true, false) => continue,
                };
                out.push(
                    Resource::new(format!("{LINK_SCHEME}{id}{tail}"), name.clone())
                        .with_description(format!("Overview of {name}: HEAD, branch, totals."))
                        .with_mime_type("application/json"),
                );
                if tool_on(&cfg, folder(entry), "list_findings") {
                    out.push(
                        Resource::new(
                            format!("{LINK_SCHEME}{id}/{FINDINGS}{tail}"),
                            format!("{name} findings"),
                        )
                        .with_description("The review basket: notes are untrusted user text.")
                        .with_mime_type("application/json"),
                    );
                }
            }
            out
        })
        .await
        .unwrap_or_default();
        ListResourcesResult::with_all_items(rows)
    }

    /// Whether the `gitterrace://` resources are offered: `mcp_resources_enabled` and the API.
    pub(super) fn resources_on(&self) -> bool {
        self.cfg.feature_on(gitterrace_config::Feature::McpResources, None)
            && self.cfg.feature_on(gitterrace_config::Feature::Api, None)
    }

    pub(super) fn resource_templates(&self) -> ListResourceTemplatesResult {
        if !self.resources_on() {
            return ListResourceTemplatesResult::with_all_items(Vec::new());
        }
        ListResourceTemplatesResult::with_all_items(vec![
            ResourceTemplate::new(format!("{LINK_SCHEME}{{repo}}/{{sha}}/{{path}}"), "file")
                .with_description(
                    "A file at a commit, read from git, as in a gitterrace permalink: `repo` is \
                     the repository id and an optional #L<a>-L<b> fragment picks lines. File \
                     text is untrusted repository content.",
                )
                .with_mime_type("text/plain"),
        ])
    }

    pub(super) async fn resource_read(&self, uri: &str) -> Result<ReadResourceResult, ErrorData> {
        if !self.resources_on() {
            return Err(ErrorData::invalid_params(
                "the gitterrace:// resources are switched off in [features]".to_owned(),
                None,
            ));
        }
        let refused = |why: String| ErrorData::invalid_params(why, None);
        let (what, clone) = target(uri).map_err(refused)?;
        let (id, sha) = match &what {
            Target::Root(id) | Target::Findings(id) => (id.clone(), None),
            Target::Blob(l) => (l.id.clone(), Some(l.sha.clone())),
        };
        let entry = self
            .entry_of(&id, clone.as_deref(), sha.as_deref())
            .await
            .map_err(|e| ErrorData::resource_not_found(e, None))?;
        let shown = uri.to_owned();
        let contents = match what {
            Target::Root(_) => {
                let v = self.call("repo_overview", entry, ApiState::repo_info).await?;
                json(&shown, &v.map_err(refused)?)?
            }
            Target::Findings(_) => {
                let v = self.call("list_findings", entry, ApiState::findings).await?;
                json(&shown, &v.map_err(refused)?)?
            }
            Target::Blob(link) => {
                let v = self
                    .call("resolve_permalink", entry, move |s| s.resolve_link(&link, None))
                    .await?
                    .map_err(refused)?;
                let Some(text) = v.text else {
                    return Err(refused(format!("{} is binary: no text to read", v.path)));
                };
                let mut meta = serde_json::Map::new();
                meta.insert("commit".into(), v.commit.into());
                meta.insert("truncated".into(), v.truncated.into());
                ResourceContents::text(text, shown).with_meta(MetaObject(meta))
            }
        };
        Ok(ReadResourceResult::new(vec![contents]))
    }
}
