//! Route handlers. Each resolves its revision first, then reads only from that commit id.

use std::sync::Arc;

use askama::Template;
use axum::{
    Json, Router,
    extract::{Query, State},
    response::{Html, Redirect, Response},
    routing::{get, post},
};
use gitterrace_git::RefKind;
use serde::Deserialize;

use crate::{
    app::{App, blocking},
    empty::Empty,
    error::Result,
    fmt,
    live::Mode,
    views,
    views::{Chrome, CommitRow, FileStatRow},
};

mod api;
mod assets;
mod commits;
mod files;
#[cfg(test)]
mod lazy_assets_tests;
mod log_query;
#[cfg(test)]
mod log_query_tests;
mod raw;

pub(crate) use assets::assets;
pub use assets::{LAZY_ASSETS, MERMAID_JS, asset_url, asset_version, font_bytes};
pub(crate) use commits::DayGroup;
use commits::{commit, log};
pub(crate) use files::prewarm_blame;
use files::{blame, blob, highlight_tail, tree, tree_root};
use raw::raw;
#[cfg(test)]
pub(crate) use raw::raw_refused;

const PAGE: usize = 50;

pub(crate) type Shared = State<Arc<App>>;

pub(crate) fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(overview))
        .route(
            "/log",
            get(|State(a): Shared| async move { Redirect::to(&format!("{}/log/HEAD", a.base)) }),
        )
        .route("/log/{rev}", get(log))
        .route("/commit/{id}", get(commit))
        .route("/diff/{rev}/{index}", get(views::diff_fragment))
        .route("/diff-find/{rev}", get(crate::diff_find::commit))
        .route("/worktree/find", get(crate::diff_find::worktree))
        .route("/tree/{rev}", get(tree_root))
        .route("/tree/{rev}/", get(tree_root))
        .route("/tree/{rev}/{*path}", get(tree))
        .route("/blob/{rev}/{*path}", get(blob))
        .route("/blame/{rev}/{*path}", get(blame))
        .route("/hl/{rev}/{*path}", get(highlight_tail))
        .route("/refs", get(refs))
        .route("/search", get(crate::search::search))
        .route("/worktree", get(worktree))
        .route(
            "/_findings",
            get(crate::basket_web::list)
                .post(crate::basket_web::add)
                .delete(crate::basket_web::remove),
        )
        .route("/_checkpoint", post(crate::checkpoints_web::checkpoint))
        .route(
            "/_viewed",
            get(crate::checkpoints_web::viewed_list).post(crate::checkpoints_web::viewed),
        )
        .route("/_viewed/all", post(crate::checkpoints_web::viewed_all))
        .route("/worktree/diff/{*path}", get(views::worktree_fragment))
        .route("/worktree/raw/{*path}", get(raw::worktree_raw))
        .route("/worktree/blob/{*path}", get(files::worktree_blob))
        .route("/api/files/{rev}", get(api::files))
        .route("/api/refs", get(api::refs))
        .route("/api/insight/{rev}", get(crate::card::root))
        .route("/api/insight/{rev}/{*path}", get(crate::card::fragment))
        .route("/api/last/{rev}", get(api::last_root))
        .route("/api/last/{rev}/{*path}", get(api::last))
        .route("/stats", get(crate::activity::page))
        .route("/stats/languages", get(crate::languages::page))
        .route("/stats/hotspots", get(crate::hotspots::page))
        .route("/stats/ownership", get(crate::ownership::page))
        .route("/stats/ownership/{author}", get(crate::risk::person))
        .route("/compare", get(crate::compare::page))
        .route("/history/{*path}", get(crate::history::page))
        .route("/stats/contributors", get(crate::insights::contributors))
        .route("/raw/{rev}/{*path}", get(raw))
        .route("/api/progress", get(progress))
        .route("/worktrees", get(crate::gitstate::worktrees))
        .route("/stashes", get(crate::gitstate::stashes))
        .route("/tag/{name}", get(crate::gitstate::tag))
        .route("/events", get(crate::live::events))
        .layer(axum::middleware::from_fn(selected_rev))
        .merge(assets())
        .fallback(crate::error::fallback)
        .with_state(Arc::clone(&app))
        .layer(axum::middleware::from_fn_with_state(app, crate::lost::in_shell))
}

/// Makes `?rev=` the selected ref for everything the request renders.
async fn selected_rev(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let rev = fmt::rev_param(req.uri().query());
    let switch = crate::switch::target(req.uri().path(), req.uri().query());
    fmt::REQUEST_SWITCH.scope(switch, fmt::REQUEST_REV.scope(rev, next.run(req))).await
}

fn page<T: Template>(t: &T) -> Result<Html<String>> {
    Ok(Html(t.render()?))
}

struct Numbers {
    /// `data-population` of the commit and merge counts: every commit.
    every: &'static str,
    /// `data-population` of the authors, files and lines: the counted commits.
    counted: &'static str,
    commits: String,
    commits_noun: &'static str,
    /// "(2 merges, 3 counted)" or empty: the overview counts every commit, the rest of the
    /// line and the insights only the counted ones.
    merges: String,
    authors: String,
    authors_noun: &'static str,
    files: String,
    files_noun: &'static str,
    additions: String,
    deletions: String,
    lines_noun: &'static str,
}

/// `?doc=` picks the tab of the about card.
#[derive(Deserialize)]
struct DocQuery {
    doc: Option<String>,
}

#[derive(Template)]
#[template(path = "overview.html")]
struct OverviewPage {
    c: Chrome,
    head: crate::pagehead::PageHead,
    totals: Option<Numbers>,
    about: Option<crate::about::About>,
    entries: Vec<views::Entry>,
    latest: Option<CommitRow>,
    /// The memoized sidebar sections; empty while indexing.
    side: String,
    /// `display.sidebar` is empty: no sidebar, the files take the full width.
    no_side: bool,
}

async fn overview(State(app): Shared, Query(q): Query<DocQuery>) -> Result<crate::guard::Styled> {
    let p = blocking(&app, move |a| {
        let rev = fmt::selected();
        let head = a.repo.resolve(&rev)?;
        let now = fmt::now();
        let recent = a.repo.log(&head, None, 0, 1)?;
        let list = a.repo.tree(&head, "")?;
        let docs = crate::about::find(&list);
        let about = crate::about::card(a, &head, &rev, "", "/", &docs, q.doc.as_deref());
        // A failed read leaves out the numbers (the cache is rebuilt behind them); the code
        // part of the overview needs no cache and still shows.
        let built = match a.source(&head)? {
            Some(src) => src
                .run(|src| {
                    let side = crate::overview_side::html(a, &head, &**src);
                    (side, Some(overview_numbers(a, &head, src)))
                })
                .or_else(|e| a.unreadable(&e).map(|()| (String::new(), None)))?,
            None => (String::new(), None),
        };
        let (side, totals) = built;
        let c = views::chrome(a, "files").live(Mode::NOTICE);
        // Only while the overview shows HEAD's commit: another revision has no upstream here.
        let upstream = if a.repo.head_state().commit.as_deref() == Some(head.as_str()) {
            // A walk that fails (a shallow clone's missing parents) leaves the counts out,
            // never the overview.
            a.repo.upstream().ok().flatten()
        } else {
            None
        };
        let counted = totals.as_ref().map(|t| {
            format!("{} {} by {} {}", t.commits, t.commits_noun, t.authors, t.authors_noun)
        });
        Ok(OverviewPage {
            head: crate::pagehead::overview_head(
                &c.name,
                &c.branch,
                upstream.as_ref(),
                counted.as_deref(),
            ),
            c: Chrome { md: about.as_ref().is_some_and(|d| d.markdown), ..c },
            totals,
            about,
            entries: views::entries(&rev, "", &list),
            latest: recent.first().map(|c| views::commit_row(c, now)),
            side,
            no_side: a.cfg().display.sidebar.is_empty(),
        })
    })
    .await?;
    Ok(crate::guard::Styled(p.render()?))
}

/// "(1 merge, 2 by bots, 3 counted)": what sets every commit apart from the counted ones, and
/// how many those are. Empty when every commit counts. Bots are named only when the options
/// leave them out.
fn apart(merges: u64, bots: u64, counted: usize, every: u64, bots_count: bool) -> String {
    if counted as u64 == every {
        return String::new();
    }
    let mut parts = Vec::new();
    if merges > 0 {
        parts.push(fmt::count(merges, "merge", "merges"));
    }
    if bots > 0 && !bots_count {
        parts.push(format!("{} by bots", fmt::thousands(bots)));
    }
    parts.push(format!("{} counted", fmt::thousands(counted)));
    format!("({})", parts.join(", "))
}

/// The overview's totals line over `src`.
fn overview_numbers(a: &App, head: &str, src: &crate::insights::Src) -> Numbers {
    let all = a.totals(head, &**src, a.defaults().into_options());
    let (e, t) = (all.every, all.counted);
    let (commits, merges) = (e.commits.value(), e.merges.value());
    Numbers {
        every: e.commits.population().as_str(),
        counted: t.commits_figure().population().as_str(),
        commits: fmt::thousands(commits),
        commits_noun: fmt::noun(commits, "commit", "commits"),
        merges: apart(merges, e.bots.value(), t.commits, commits, a.defaults().bots),
        authors: fmt::thousands(t.authors),
        authors_noun: fmt::noun(t.authors, "author", "authors"),
        files: fmt::thousands(t.files),
        files_noun: fmt::noun(t.files, "file touched", "files touched"),
        additions: fmt::thousands(t.additions),
        deletions: fmt::thousands(t.deletions),
        lines_noun: fmt::noun(t.additions + t.deletions, "line", "lines"),
    }
}

#[derive(Template)]
#[template(path = "refs.html")]
struct RefsPage {
    c: Chrome,
    head: crate::pagehead::PageHead,
    branches: Vec<CommitRow>,
    tags: Vec<CommitRow>,
    remotes: Vec<CommitRow>,
    worktrees: Vec<crate::gitstate::WorktreeRow>,
    stashes: Vec<crate::gitstate::StashRow>,
    no_branches: Option<Empty>,
    /// Set only when the whole page has nothing to show.
    nothing: Option<Empty>,
    branches_cut: Option<RefsCut>,
    tags_cut: Option<RefsCut>,
    remotes_cut: Option<RefsCut>,
}

/// Rows each section of `/refs` renders unless asked for all. A row reads its commit (and a
/// branch walks its divergence), so a repository with thousands of tags took seconds; the
/// newest rows are the ones a visitor looks for, and `?all=1` lists every one.
pub(crate) const REFS_SHOWN: usize = 100;

#[derive(Deserialize)]
struct RefsQuery {
    all: Option<String>,
}

/// A section cut at [`REFS_SHOWN`]: how many exist, and the link to all of them.
struct RefsCut {
    said: String,
    href: String,
    label: String,
}

async fn refs(State(app): Shared, Query(q): Query<RefsQuery>) -> Result<Html<String>> {
    let p = blocking(&app, move |a| {
        let all = a.repo.refs()?;
        let now = fmt::now();
        let limit = if q.all.as_deref() == Some("1") { usize::MAX } else { REFS_SHOWN };
        let total = |k: RefKind| all.iter().filter(|r| r.kind == k).count();
        let tags = views::ref_rows(a, &all, RefKind::Tag, now, limit)?;
        let branches = crate::gitstate::branch_rows(a, &all, limit)?;
        let remotes = views::ref_rows(a, &all, RefKind::Remote, now, limit)?;
        let cut = |k: RefKind, shown: usize, one: &'static str, many: &'static str| {
            let n = total(k);
            (n > shown).then(|| RefsCut {
                said: format!("{}, {} shown.", fmt::count(n, one, many), fmt::thousands(shown)),
                href: fmt::href("/refs?all=1"),
                label: format!("Show all {}", fmt::count(n, one, many)),
            })
        };
        let branches_cut = cut(RefKind::Branch, branches.len(), "branch", "branches");
        let tags_cut = cut(RefKind::Tag, tags.len(), "tag", "tags");
        let remotes_cut = cut(RefKind::Remote, remotes.len(), "remote branch", "remote branches");
        let (worktrees, stashes) = if crate::gitstate::local_state(a) {
            (crate::gitstate::worktree_rows(a)?, crate::gitstate::stash_rows(a)?)
        } else {
            (Vec::new(), Vec::new())
        };
        let nothing = (branches.is_empty()
            && tags.is_empty()
            && remotes.is_empty()
            && worktrees.is_empty()
            && stashes.is_empty())
        .then(|| Empty::new("No branches, tags or remotes."));
        Ok(RefsPage {
            c: views::chrome(a, "refs").live(Mode::REFS),
            head: crate::pagehead::refs_head(
                total,
                crate::compare::compare_href(crate::compare::latest_tag(&all).as_deref(), "HEAD"),
            ),
            no_branches: branches.is_empty().then(|| Empty::new("No branches.")),
            nothing,
            branches,
            tags,
            remotes,
            worktrees,
            stashes,
            branches_cut,
            tags_cut,
            remotes_cut,
        })
    })
    .await?;
    page(&p)
}

#[derive(Template)]
#[template(path = "pending.html")]
struct PendingPage {
    c: Chrome,
    page_head: crate::pagehead::PageHead,
    /// Set when a newer build owns the cache: this one leaves it alone instead of indexing.
    newer: Option<String>,
    /// The repository's state as the page is rendered; the script follows it from there.
    state: &'static str,
    head: crate::dochead::DocHead,
}

/// Runs `build` over the tip's insights source, or yields the progress page while none exist
/// yet. The flag says the page was built from a source: only such a page may be memoized, as
/// the indexing page can be rendered just before the index turns ready and would then be
/// served after it.
pub(crate) async fn with_records<T: Template + Send + 'static>(
    app: &Arc<App>,
    tab: &'static str,
    build: impl FnOnce(&App, &crate::insights::Src, Chrome) -> T + Send + 'static,
) -> Result<(Html<String>, bool)> {
    let (html, served) = blocking(app, move |a| {
        let head = a.repo.resolve(&fmt::selected())?;
        let c = views::chrome(a, "stats").live(Mode::NOTICE);
        // The page is rendered inside the check: a storage error meanwhile refuses it, so it
        // is neither shown nor memoized, and the cache is rebuilt behind the indexing page.
        if let Some(src) = a.source(&head)? {
            match src.run(|s| build(a, s, c).render()) {
                Ok(html) => return Ok((html?, true)),
                Err(e) => a.unreadable(&e)?,
            }
        }
        let c = views::chrome(a, "stats").live(Mode::NOTICE);
        if let Some(read) = a.far(&head) {
            return Ok((crate::far::render(c, tab, read)?, false));
        }
        Ok((pending(a, tab)?, false))
    })
    .await?;
    Ok((Html(html), served))
}

/// The page that stands in for `tab` while its data is not there yet: the index is building,
/// or the warm-up is still rendering it. It follows the repository's state and fills in once
/// ready. Never memoized.
pub(crate) fn pending(a: &App, tab: &'static str) -> Result<String> {
    let c = views::chrome(a, "stats").live(Mode::NOTICE);
    Ok(PendingPage {
        c,
        state: a.state().label(),
        page_head: crate::pagehead::waiting_head(tab),
        newer: a.index.newer_format().map(|v| {
            // The cache folder is a path on the host; a public visitor gets no path.
            let dir = if a.public() {
                "its cache folder".to_owned()
            } else {
                a.index.dir().display().to_string()
            };
            format!(
                "The history cache was written by a newer gitterrace (format {v}, this \
                         build reads {}). It is left untouched: run the newer build, or delete \
                         {dir} to rebuild it here.",
                gitterrace_index::FORMAT_VERSION,
            )
        }),
        head: crate::dochead::DocHead {
            title: "Indexing history".to_owned(),
            ..crate::dochead::DocHead::default()
        },
    }
    .render()?)
}

#[derive(serde::Serialize)]
struct ProgressBody {
    done: usize,
    total: usize,
    /// Queued, indexing, warming, ready or failed.
    state: crate::app::RepoState,
    /// `state` is ready: kept for the readers that only wait for it.
    ready: bool,
    /// Idle releases so far, see `App::release_idle`.
    releases: u64,
    /// Wall time, CPU seconds and worker busy share per step of the last index update, the
    /// running one so far.
    phases: Vec<gitterrace_index::PhaseTime>,
    /// The step running now, so a sampler can charge memory to it.
    phase: Option<&'static str>,
    /// Peak resident set in bytes of the last index child, read by the child itself at its
    /// end. `null` before one finished, for an in-process update, or where the system cannot
    /// say (neither macOS nor Linux).
    index_peak_bytes: Option<u64>,
    /// What `index_peak_bytes` is: "rss" (macOS peak resident set), "hwm" (Linux `VmHWM`),
    /// `null` when the bytes are. Never the physical footprint, so never compare across kinds.
    index_peak_kind: Option<&'static str>,
}

async fn progress(State(app): Shared) -> Json<ProgressBody> {
    let p = app.progress();
    let (phases, phase) = app.index.phases();
    let state = app.state();
    Json(ProgressBody {
        phases,
        phase,
        done: p.done,
        total: p.total,
        state,
        ready: state == crate::app::RepoState::Ready,
        releases: app.releases(),
        index_peak_bytes: app.index_peak(),
        index_peak_kind: app.index_peak_kind(),
    })
}

#[derive(Template)]
#[template(path = "worktree.html")]
struct WorktreePage {
    c: Chrome,
    head: crate::pagehead::PageHead,
    files_summary: String,
    tools: String,
    omitted: bool,
    plan: String,
    files: Vec<WorktreeFileRow>,
    rail: String,
    diff: String,
    clean: bool,
    empty: Empty,
    adds: String,
    dels: String,
}

/// One row of the working tree's file list: its stat and where the file opens on disk, empty
/// for a deleted file.
struct WorktreeFileRow {
    stat: FileStatRow,
    blob: String,
}

async fn worktree(
    State(app): Shared,
    Query(q): Query<crate::worktree_scope::ScopeQuery>,
) -> Result<Html<String>> {
    let scope = q.scope();
    let since = q.since().map(str::to_owned);
    let until = q.until().map(str::to_owned);
    let p = blocking(&app, move |a| {
        // Taken before the diff: an edit in between shows once more, never not at all. The
        // oldest render not yet compared stays: a newer one may already hold an edit an older
        // tab has not seen.
        let sig = gitterrace_git::worktree_signature(&a.repo).ok();
        if let Ok(mut g) = a.wt_rendered.lock()
            && g.is_none()
        {
            *g = sig;
        }
        let review = crate::checkpoints_web::read(a, scope, since.as_deref(), until.as_deref())?;
        let files = &review.files;
        let tabs = review
            .tabs(crate::worktree_scope::tabs(scope, gitterrace_git::worktree_counts(&a.repo)?));
        let (adds, dels) =
            files.iter().fold((0, 0), |(x, y), f| (x + f.additions, y + f.deletions));
        let stats: Vec<WorktreeFileRow> = files
            .iter()
            .enumerate()
            .map(|(i, f)| WorktreeFileRow {
                stat: views::file_stat(i, f),
                blob: if f.kind == gitterrace_git::ChangeKind::Deleted {
                    String::new()
                } else {
                    fmt::href(&format!("/worktree/blob/{}", fmt::enc_path(&f.path)))
                },
            })
            .collect();
        let mut head = crate::pagehead::worktree_head(files.len(), adds.into(), dels.into(), tabs);
        head.tools = review.bar();
        let (diff, folded) = views::diff_sections(
            &views::Render::of(a),
            views::DiffSource::Worktree {
                generated: &views::worktree_generated(&a.repo, files),
                scope,
                since: review.since_id(),
                until: review.until_id(),
            },
            files,
        );
        // Marks are placed by the anchors, which compare with the disk: only the page of the
        // whole uncommitted change shows the same lines.
        let diff = if scope == gitterrace_types::WorktreeScope::All && review.since_id().is_none() {
            let marks = crate::blob_marks::diff_marks(a, None);
            crate::blob_marks::apply_diff(diff, &marks)
        } else {
            diff
        };
        Ok(WorktreePage {
            head,
            c: views::chrome(a, "files").live(Mode::WORKTREE),
            // A checkpoint page has its own note to show even when nothing changed since.
            clean: files.is_empty() && review.since_id().is_none(),
            empty: Empty::new(crate::worktree_scope::empty_text(scope))
                .step("Browse the commits", fmt::href("/log/HEAD")),
            rail: crate::file_rail::render(stats.iter().map(|r| &r.stat)),
            diff,
            adds: fmt::thousands(adds),
            dels: fmt::thousands(dels),
            files_summary: fmt::count(stats.len(), "changed file", "changed files"),
            // The plan reads the working tree: a comparison of two checkpoints has none.
            plan: if review.until_id().is_some() {
                String::new()
            } else {
                crate::review_panel::render(
                    a,
                    &crate::review_panel::Source::Worktree { scope, since: review.since_id() },
                )
            },
            omitted: review.files_omitted(),
            tools: review.since_note()
                + &review.picker()
                + &crate::diff_find::toolbar(stats.len(), folded),
            files: stats,
        })
    })
    .await?;
    page(&p)
}

#[cfg(test)]
mod tests;
