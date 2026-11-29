//! A code search result in a multi-repository server links into its own repository. The scan
//! runs on worker threads, which do not see the request's URL prefix, so a link built there
//! lost `/r/<name>`. Every link to a blob on the results page must carry the prefix.

use gitterrace_testkit::Fixture;

#[tokio::test(flavor = "multi_thread")]
async fn code_search_results_keep_the_repository_prefix() {
    let root = tempfile::tempdir().expect("tmp");
    let (a, b) = (root.path().join("alpha"), root.path().join("beta"));
    for p in [&a, &b] {
        let _fixture = Fixture::init(p)
            .write("docs/README.md", "needle here\n")
            .write("src/main.rs", "fn main() { /* needle */ }\n")
            .commit("feat: first");
    }
    let router = gitterrace_web::multi_router(vec![a, b]).expect("router");
    for name in ["alpha", "beta"] {
        let uri = format!("/r/{name}/search?q=needle&kind=code&rev=HEAD");
        let (router, uri) = (&router, uri.as_str());
        let page = gitterrace_testkit::wait::until_moving(
            gitterrace_testkit::wait::deadline(),
            uri,
            || async move {
                let (_, body) = gitterrace_testkit::get(router, uri).await;
                (body.contains("/blob/"), body)
            },
        )
        .await;
        let blobs: Vec<&str> = page
            .split("href=\"")
            .skip(1)
            .filter_map(|s| s.split('"').next())
            .filter(|h| h.contains("/blob/"))
            .collect();
        assert!(blobs.len() >= 2, "code matches expected on {uri}: {page}");
        let prefix = format!("/r/{name}/");
        for h in blobs {
            assert!(h.starts_with(&prefix), "{h} escapes {prefix}");
        }
    }
}
