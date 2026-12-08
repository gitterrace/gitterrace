use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, Request, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use gitterrace_types::api::{
    BlameResponse, BlobResponse, CheckpointsResponse, CommitResponse, CommitSessions,
    CompareResponse, ContributorsResponse, EndpointDoc, FileInsight, FindingsResponse,
    IndexResponse, InsightList, InsightResponse, LogResponse, ParamDoc, RefsResponse, RepoResponse,
    ReviewPlan, TreeResponse, ViewedResponse, WorkState, WorktreeResponse,
};
use serde::{Deserialize, Serialize};

use crate::core::ApiState;
use crate::endpoints::{self, ENDPOINTS};
use crate::error::ApiError;
use crate::insights;

type Reply<T> = Result<Json<T>, ApiError>;

/// The read-only JSON API. Nest it under `/api/v1`. Routes come from [`ENDPOINTS`], so an
/// endpoint cannot exist without its documentation, and each refuses a parameter it does not
/// list.
pub fn router(state: ApiState) -> Router {
    ENDPOINTS
        .iter()
        .fold(Router::new(), |r, e| {
            let params = e.params;
            let route = (e.route)()
                .layer(middleware::from_fn(move |req, next| known_params(params, req, next)));
            r.route(e.path, route)
        })
        .layer(middleware::from_fn_with_state(state.clone(), etag))
        .with_state(state)
}

/// Runs a blocking read off the async runtime, holding one of the state's job slots until
/// the read exits.
async fn blocking<T, F>(state: &ApiState, f: F) -> Reply<T>
where
    T: Serialize + Send + 'static,
    F: FnOnce(&ApiState) -> Result<T, ApiError> + Send + 'static,
{
    let state = state.clone();
    let slot = state
        .job_slot()
        .await
        .ok_or_else(|| ApiError::Task("blocking job slots closed".to_owned()))?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        f(&state)
    })
    .await
    .map_err(|e| ApiError::Task(e.to_string()))?
    .map(Json)
}

/// Refuses a query key the endpoint does not list with 400: an unread key would answer
/// unfiltered numbers to a caller who thinks they are filtered.
async fn known_params(
    params: &'static [ParamDoc],
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let unknown = req.uri().query().and_then(|q| {
        q.split('&')
            .map(|kv| kv.split_once('=').map_or(kv, |(k, _)| k))
            .find(|k| !k.is_empty() && !params.iter().any(|p| p.name == *k))
            .map(str::to_owned)
    });
    match unknown {
        Some(k) => {
            let known: Vec<&str> = params.iter().map(|p| p.name.as_ref()).collect();
            let known = if known.is_empty() { "none".to_owned() } else { known.join(", ") };
            ApiError::BadRequest(format!(
                "unknown parameter `{k}`. Known: {known}. Select commits with `q`"
            ))
            .into_response()
        }
        None => next.run(req).await,
    }
}

/// Answers `If-None-Match` with 304 and tags every response with [`ApiState::etag`].
async fn etag(
    State(state): State<ApiState>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    // The working tree, checkpoints, marks and findings change with no ref moving: a tag would
    // answer 304 to a stale copy. An endpoint that reads any of them belongs here.
    if matches!(
        req.uri().path(),
        "/worktree" | "/checkpoints" | "/viewed" | "/findings" | "/review_plan" | "/work_state"
    ) {
        return next.run(req).await;
    }
    let slot = state.job_slot().await;
    let tag = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        state.etag()
    })
    .await
    .ok()
    .flatten();
    let Some(tag) = tag else {
        return next.run(req).await;
    };
    let matches = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == tag));
    let mut res = if matches && req.method() == axum::http::Method::GET {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        next.run(req).await
    };
    if let Ok(v) = HeaderValue::from_str(&tag) {
        res.headers_mut().insert(header::ETAG, v);
    }
    res
}

pub(crate) async fn checkpoints(State(s): State<ApiState>) -> Reply<CheckpointsResponse> {
    blocking(&s, ApiState::checkpoints).await
}

pub(crate) async fn findings(State(s): State<ApiState>) -> Reply<FindingsResponse> {
    blocking(&s, ApiState::findings).await
}

pub(crate) async fn viewed(State(s): State<ApiState>) -> Reply<ViewedResponse> {
    blocking(&s, ApiState::viewed).await
}

pub(crate) async fn index() -> Json<IndexResponse> {
    Json(index_body(|_| true, true))
}

/// The `GET /` answer listing only the endpoints `keep` serves, and the insights only when
/// `insights` is set: a server with a feature off lists no endpoint of it.
pub fn index_body(keep: impl Fn(&str) -> bool, insights: bool) -> IndexResponse {
    let mut generator = endpoints::generator();
    let endpoints = endpoints::all()
        .iter()
        .filter(|e| keep(e.path))
        .map(|e| EndpointDoc {
            params: e.params.to_vec(),
            path: e.path.to_owned(),
            returns: e.returns(&mut generator),
            summary: e.summary.to_owned(),
        })
        .collect();
    let insights = if insights { insights::index().insights } else { Vec::new() };
    IndexResponse { endpoints, insights, version: 1 }
}

pub(crate) async fn repo(State(s): State<ApiState>) -> Reply<RepoResponse> {
    blocking(&s, ApiState::repo_info).await
}

pub(crate) async fn refs(State(s): State<ApiState>) -> Reply<RefsResponse> {
    blocking(&s, ApiState::refs).await
}

#[derive(Deserialize)]
pub(crate) struct LogQuery {
    rev: Option<String>,
    path: Option<String>,
    page: Option<usize>,
    per_page: Option<usize>,
}

pub(crate) async fn log(
    State(s): State<ApiState>,
    Query(q): Query<LogQuery>,
) -> Reply<LogResponse> {
    blocking(&s, move |s| s.log(q.rev.as_deref(), q.path.as_deref(), q.page, q.per_page)).await
}

#[derive(Deserialize)]
pub(crate) struct CommitQuery {
    diff: Option<bool>,
    max_lines: Option<usize>,
}

pub(crate) async fn commit(
    State(s): State<ApiState>,
    Path(id): Path<String>,
    Query(q): Query<CommitQuery>,
) -> Reply<CommitResponse> {
    blocking(&s, move |s| s.commit(&id, q.diff.unwrap_or(true), q.max_lines)).await
}

pub(crate) async fn commit_sessions(
    State(s): State<ApiState>,
    Path(id): Path<String>,
) -> Reply<CommitSessions> {
    blocking(&s, move |s| s.commit_sessions(&id)).await
}

#[derive(Deserialize)]
pub(crate) struct CompareQuery {
    base: Option<String>,
    head: Option<String>,
    path: Option<String>,
    three_dot: Option<bool>,
    max_lines: Option<usize>,
}

pub(crate) async fn compare(
    State(s): State<ApiState>,
    Query(q): Query<CompareQuery>,
) -> Reply<CompareResponse> {
    let base = q
        .base
        .filter(|b| !b.is_empty())
        .ok_or_else(|| ApiError::BadRequest("missing query parameter: base".into()))?;
    blocking(&s, move |s| {
        s.compare(&base, q.head.as_deref(), q.path.as_deref(), q.three_dot, q.max_lines)
    })
    .await
}

#[derive(Deserialize)]
pub(crate) struct WorktreeQuery {
    since: Option<String>,
    until: Option<String>,
    scope: Option<String>,
    max_lines: Option<usize>,
}

pub(crate) async fn worktree(
    State(s): State<ApiState>,
    Query(q): Query<WorktreeQuery>,
) -> Reply<WorktreeResponse> {
    blocking(&s, move |s| {
        s.worktree_diff_until(
            q.scope.as_deref(),
            q.max_lines,
            q.since.as_deref(),
            q.until.as_deref(),
        )
    })
    .await
}

#[derive(Deserialize)]
pub(crate) struct WorkStateQuery {
    since: Option<String>,
    commits: Option<usize>,
}

pub(crate) async fn work_state(
    State(s): State<ApiState>,
    Query(q): Query<WorkStateQuery>,
) -> Reply<WorkState> {
    blocking(&s, move |s| s.work_state(q.since.as_deref(), q.commits)).await
}

#[derive(Deserialize)]
pub(crate) struct TreeQuery {
    rev: Option<String>,
    path: Option<String>,
}

pub(crate) async fn tree(
    State(s): State<ApiState>,
    Query(q): Query<TreeQuery>,
) -> Reply<TreeResponse> {
    blocking(&s, move |s| s.tree(q.rev.as_deref(), q.path.as_deref())).await
}

#[derive(Deserialize)]
pub(crate) struct FileQuery {
    rev: Option<String>,
    path: Option<String>,
    start_line: Option<usize>,
    limit: Option<usize>,
}

fn need_path(q: &FileQuery) -> Result<String, ApiError> {
    q.path
        .clone()
        .filter(|p| !p.is_empty())
        .ok_or_else(|| ApiError::BadRequest("missing query parameter: path".into()))
}

pub(crate) async fn blob(
    State(s): State<ApiState>,
    Query(q): Query<FileQuery>,
) -> Reply<BlobResponse> {
    let path = need_path(&q)?;
    blocking(&s, move |s| s.blob(q.rev.as_deref(), &path, q.start_line, q.limit)).await
}

pub(crate) async fn blame(
    State(s): State<ApiState>,
    Query(q): Query<FileQuery>,
) -> Reply<BlameResponse> {
    let path = need_path(&q)?;
    blocking(&s, move |s| s.blame(q.rev.as_deref(), &path)).await
}

pub(crate) async fn contributors(
    State(s): State<ApiState>,
    Query(q): Query<InsightQuery>,
) -> Reply<ContributorsResponse> {
    let InsightQuery { rev, params } = q;
    blocking(&s, move |s| s.contributors(rev.as_deref(), &params)).await
}

#[derive(Deserialize)]
pub(crate) struct CardQuery {
    rev: Option<String>,
    path: Option<String>,
    #[serde(flatten)]
    params: insights::Params,
}

pub(crate) async fn file_insight(
    State(s): State<ApiState>,
    Query(q): Query<CardQuery>,
) -> Reply<FileInsight> {
    let path =
        q.path.ok_or_else(|| ApiError::BadRequest("missing query parameter: path".into()))?;
    blocking(&s, move |s| s.file_insight(q.rev.as_deref(), &path, &q.params)).await
}

#[derive(Deserialize)]
pub(crate) struct PlanQuery {
    source: Option<String>,
    base: Option<String>,
    head: Option<String>,
    three_dot: Option<bool>,
    scope: Option<String>,
    since: Option<String>,
    #[serde(flatten)]
    params: insights::Params,
}

pub(crate) async fn review_plan(
    State(s): State<ApiState>,
    Query(q): Query<PlanQuery>,
) -> Reply<ReviewPlan> {
    blocking(&s, move |s| {
        let req = crate::PlanRequest {
            source: q.source.as_deref(),
            base: q.base.as_deref(),
            head: q.head.as_deref(),
            three_dot: q.three_dot,
            scope: q.scope.as_deref(),
            since: q.since.as_deref(),
        };
        s.review_plan(&req, &q.params)
    })
    .await
}

pub(crate) async fn insight_list() -> Json<InsightList> {
    Json(insights::index())
}

#[derive(Deserialize)]
pub(crate) struct InsightQuery {
    rev: Option<String>,
    #[serde(flatten)]
    params: insights::Params,
}

pub(crate) async fn insight(
    State(s): State<ApiState>,
    Path(name): Path<String>,
    Query(q): Query<InsightQuery>,
) -> Reply<InsightResponse> {
    let InsightQuery { rev, params } = q;
    blocking(&s, move |s| s.insight(&name, rev.as_deref(), &params)).await
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{HeaderValue, Request, StatusCode, header};
    use gitterrace_types::api::NewFinding;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use crate::tests::fixture;
    use crate::{ApiState, ENDPOINTS, router};

    /// The status, the tag and the body of one request, sent with `tag` as `If-None-Match`.
    async fn fetch(
        state: &ApiState,
        uri: &str,
        tag: Option<&HeaderValue>,
    ) -> (StatusCode, Option<HeaderValue>, Vec<u8>) {
        let mut req = Request::get(uri);
        if let Some(t) = tag {
            req = req.header(header::IF_NONE_MATCH, t.clone());
        }
        let res = router(state.clone())
            .oneshot(req.body(Body::empty()).expect("req"))
            .await
            .expect("res");
        let (status, tag) = (res.status(), res.headers().get(header::ETAG).cloned());
        let body = res.into_body().collect().await.expect("body").to_bytes().to_vec();
        (status, tag, body)
    }

    /// Guard class: a 304 is only ever answered for a body that did not change. Every
    /// registered endpoint is read, then this machine's state changes with no ref moving (an
    /// edited file, a checkpoint, a finding, a viewed mark), and wherever the old tag still
    /// gets 304 the body must read as before.
    #[tokio::test]
    async fn no_endpoint_answers_304_after_local_state_changed_its_body() {
        let (d, s) = fixture();
        let uris: Vec<String> = ENDPOINTS
            .iter()
            .map(|e| {
                let path = e.path.replace("{id}", "HEAD").replace("{name}", "totals");
                let query: Vec<String> = e
                    .params
                    .iter()
                    .filter(|p| p.required)
                    .map(|p| {
                        format!("{}={}", p.name, if p.name == "base" { "HEAD" } else { "a.txt" })
                    })
                    .collect();
                if query.is_empty() { path } else { format!("{path}?{}", query.join("&")) }
            })
            .collect();
        let mut before = Vec::new();
        for uri in &uris {
            before.push(fetch(&s, uri, None).await);
        }

        std::fs::write(d.path().join("a.txt"), "edited\n").expect("write");
        s.checkpoint_create("start", false).expect("checkpoint");
        let new = NewFinding {
            kind: "file".into(),
            lines: None,
            note: "check a".into(),
            path: Some("a.txt".into()),
            query: None,
            rev: "HEAD".into(),
            sha: None,
        };
        s.finding_add(&new).expect("finding");
        s.viewed_set(&[("a.txt".to_owned(), "patch".to_owned())], true).expect("viewed");

        let (mut kept, mut changed) = (0, Vec::new());
        for (uri, (_, tag, old)) in uris.iter().zip(&before) {
            let (_, _, fresh) = fetch(&s, uri, None).await;
            if fresh != *old {
                changed.push(uri.as_str());
            }
            let (status, _, _) = fetch(&s, uri, tag.as_ref()).await;
            if status == StatusCode::NOT_MODIFIED {
                kept += 1;
                assert!(fresh == *old, "{uri} answers 304 to a body that changed");
            }
        }
        assert!(kept > 0, "no endpoint answered 304, so nothing was checked");
        for uri in ["/worktree", "/checkpoints", "/findings", "/viewed", "/work_state"] {
            assert!(changed.contains(&uri), "{uri} did not change: {changed:?}");
        }
    }
}
