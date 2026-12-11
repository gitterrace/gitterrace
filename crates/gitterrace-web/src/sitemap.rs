//! The registry of what the server answers, outside `/api/v1`.
//!
//! (That has its own in `gitterrace-api`.) The architecture page renders it, and
//! `security_class_tests` fails when the built routers hold a route without an entry here.

/// One row of the route table.
pub struct Page {
    pub shown: &'static str,
    pub does: &'static str,
    /// Every route literal this row covers, exactly as written in the routers.
    pub routes: &'static [&'static str],
}

const fn page(shown: &'static str, does: &'static str, routes: &'static [&'static str]) -> Page {
    Page { shown, does, routes }
}

/// Every route a repository serves, under its `/r/{name}/`, then the ones outside it.
pub const PAGES: &[Page] = &[
    page(
        "`/`",
        "README, last commit, file list, key numbers. The server's own `/` forwards to the one \
        repository, or lists several",
        &["/"],
    ),
    page(
        "`/tree`, `/blob`, `/raw`, `/blame` `/{rev}/{path}`",
        "Files: listing, highlighted view (large files load in chunks), bytes, authorship",
        &[
            "/tree/{rev}",
            "/tree/{rev}/",
            "/tree/{rev}/{*path}",
            "/blob/{rev}/{*path}",
            "/hl/{rev}/{*path}",
            "/raw/{rev}/{*path}",
            "/blame/{rev}/{*path}",
        ],
    ),
    page(
        "`/log/{rev}`, `/history/{path}`, `/compare`",
        "Commits, one file's history, two revisions",
        &["/log", "/log/{rev}", "/history/{*path}", "/compare"],
    ),
    page(
        "`/commit/{id}`, `/diff/{rev}/{index}`, `/diff-find/{rev}`",
        "A commit's diff, large files fold and load on demand",
        &["/commit/{id}", "/diff/{rev}/{index}", "/diff-find/{rev}"],
    ),
    page(
        concat!(
            "`/refs`, `/tag/{name}`, `/worktrees`, `/stashes`, `/worktree`, ",
            "`/worktree/diff/{path}`, `/worktree/find`, `/worktree/raw/{path}`, ",
            "`/worktree/blob/{path}`",
        ),
        concat!(
            "Git state: branches, tags, worktrees, stashes and uncommitted changes, ",
            "each file as diff, bytes or page",
        ),
        &[
            "/refs",
            "/tag/{name}",
            "/worktrees",
            "/stashes",
            "/worktree",
            "/worktree/diff/{*path}",
            "/worktree/find",
            "/worktree/raw/{*path}",
            "/worktree/blob/{*path}",
        ],
    ),
    page("`/search`", "Code and commit search", &["/search"]),
    page(
        "`/stats`, `/stats/{page}`",
        "Insights on the shared filter: activity, contributors, hotspots, languages, \
        ownership, see [using.md](using.md). `?rev=` follows any ref",
        &[
            "/stats",
            "/stats/languages",
            "/stats/hotspots",
            "/stats/ownership",
            "/stats/ownership/{author}",
            "/stats/contributors",
        ],
    ),
    page(
        "`/events`, `/api/{files,refs,last,insight,progress}`",
        "Live updates and the fragments pages fetch, such as a file's card",
        &[
            "/events",
            "/api/files/{rev}",
            "/api/refs",
            "/api/insight/{rev}",
            "/api/insight/{rev}/{*path}",
            "/api/last/{rev}",
            "/api/last/{rev}/{*path}",
            "/api/progress",
        ],
    ),
    page("`/api/v1/...`", "JSON API, see [api.md](api.md)", &[]),
    page(
        "`/go/{repo-id}/{sha}/{path}`",
        "Permalink: finds the served repository by id",
        &["/go/{*rest}"],
    ),
    page(
        "`/_send/targets`",
        "Send to targets as JSON template parts, filled in by the page",
        &["/_send/targets", "/r/{name}/_send/targets"],
    ),
    page(
        "`/r/{name}/...`, `/api/repos`",
        "The prefix of every per-repository row above, also when one is served; and the \
        server-wide list the switcher reads",
        &["/r/{name}", "/r/{name}/", "/r/{name}/{*rest}", "/api/repos"],
    ),
    page(
        "`/_dirty`",
        "The repositories with uncommitted work, as JSON the home page fetches to fill its chips \
         after the rows render",
        &["/_dirty"],
    ),
    page(
        "`POST /_repos`, `DELETE /_repos`, `GET /_repos?nonce=N`",
        "Adds or removes a repository on the running server for `git terrace open` and `remove`, \
        loopback only, see [security.md](security.md)",
        &["/_repos"],
    ),
    page(
        "`POST /_checkpoint`, `GET`/`POST /_viewed`, `POST /_viewed/all`",
        "The working tree page's writes: take a checkpoint, mark files viewed. Owner-only, see \
        [security.md](security.md)",
        &["/_checkpoint", "/_viewed", "/_viewed/all"],
    ),
    page(
        "`/_findings`",
        "The review basket: `GET` lists, `POST` adds, `DELETE` removes. Writes are owner-only, see \
        [security.md](security.md)",
        &["/_findings"],
    ),
    page(
        "`/_launch`",
        "Owner launch: `POST` hands the holder of the 0600 secret a one-time ticket, `GET ?t=` \
        spends it and sets the HttpOnly owner cookie every write needs",
        &["/_launch"],
    ),
    page(
        "`/_owner`, `/_owner/pair`, `/_owner/pair/redeem`",
        "Sign in a read-only tab: a code printed in the server's terminal, typed back for the \
        owner cookie, see [security.md](security.md)",
        &["/_owner", "/_owner/pair", "/_owner/pair/redeem"],
    ),
    page(
        "`/_settings`, `/_settings/file`, `POST /_settings/check`",
        "The settings page: a form and an editor for `config.toml` and `actions.toml`, local \
        servers only, see [security.md](security.md)",
        &["/_settings", "/_settings/file", "/_settings/check"],
    ),
];

#[cfg(test)]
mod tests {
    use super::PAGES;

    /// Long cells wrap the table into a tall column on a phone: the details belong in the
    /// linked page.
    const MAX_DOES: usize = 150;

    #[test]
    fn route_descriptions_stay_short_enough_for_a_phone_table() {
        let long: Vec<(&str, usize)> = PAGES
            .iter()
            .map(|p| (p.shown, p.does.chars().count()))
            .filter(|(_, n)| *n > MAX_DOES)
            .collect();
        assert!(long.is_empty(), "cells over {MAX_DOES} chars: {long:?}");
    }
}
