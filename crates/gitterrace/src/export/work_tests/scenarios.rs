//! What a counted run does: exports of a growing repository, and the link scan over one page
//! that grows. Runs in a child process of its own (see `work_tests.rs`), because the counters
//! are the process's.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use gitterrace_testkit::Fixture;
use gitterrace_types::work::{self, Counter};

use crate::export::relative::{MARKERS, link_spans};
use crate::export::work_tests::check::Counts;
use crate::export::{export, scope_of};

/// Commits of the repositories exported: pages grow with them, nine times over. Three sizes, so
/// the cost of a page is judged at two steps and a quadratic scan shows as a rising slope.
pub(super) const PAGE_SIZES: [usize; 3] = [8, 24, 72];

/// Times the base page's links, so the one page doubles and doubles again.
pub(super) const LINK_SIZES: [usize; 3] = [1, 2, 4];

/// Anchors in the base page, some 20 KB of markup. The old scan read the rest of the page at
/// every one of them: a count of bytes shows that at this size, where a clock would not.
const BASE_LINKS: usize = 300;

/// Every `n`th anchor is followed by an image. The page has no `url(`: the marker the old
/// scan searched for to the end of the page at every link.
const IMAGE_EVERY: usize = 7;

/// A linear history: `commits` commits, each adding one file under `src/`. The date is pinned,
/// so no relative date of a page changes with the day it runs.
fn history(dir: &Path, commits: usize) -> Fixture {
    let mut f = Fixture::init(dir).at("2024-01-01T12:00:00Z");
    for i in 0..commits {
        f = f
            .write(&format!("src/f{i:03}.txt"), &format!("file {i}\n"))
            .commit(&format!("add {i}"));
    }
    f
}

/// One page of `times * BASE_LINKS` anchors, a few images among them, with no `url(`.
pub(super) fn links_page(times: usize) -> String {
    let mut html = String::from("<!doctype html><title>links</title><main>\n");
    for i in 0..times * BASE_LINKS {
        writeln!(html, "<a href=\"/blob/HEAD/dir/file-{i:05}.txt\">file {i}</a>")
            .expect("write to a String");
        if i.is_multiple_of(IMAGE_EVERY) {
            writeln!(html, "<img src=\"/raw/HEAD/img-{i:05}.png\" alt=\"i {i}\">")
                .expect("write to a String");
        }
    }
    html.push_str("</main>\n");
    html
}

fn snapshot() -> BTreeMap<String, u64> {
    Counter::ALL.iter().map(|k| (k.name().to_owned(), work::read(*k))).collect()
}

/// The counts of exporting a repository of `commits` commits, the whole of it in scope.
async fn export_of(commits: usize) -> BTreeMap<String, u64> {
    let dir = tempfile::tempdir().expect("tempdir");
    let fx = history(&dir.path().join("r"), commits);
    let scope = scope_of(commits + 1, 64 * 1024, false);
    // The fixture build and the router's start are no part of the count.
    work::reset();
    export(&[fx.path().to_path_buf()], &dir.path().join("out"), &scope, None)
        .await
        .expect("export");
    snapshot()
}

/// The counts of scanning `links_page(times)` once, as the export does for a page.
fn scan_of(times: usize) -> BTreeMap<String, u64> {
    let html = links_page(times);
    work::reset();
    let found = link_spans(&html, &MARKERS).count();
    let want = times * BASE_LINKS
        + (0..times * BASE_LINKS).filter(|i| i.is_multiple_of(IMAGE_EVERY)).count();
    assert_eq!(found, want, "the scan must find every target, or its count means nothing");
    snapshot()
}

/// Every scenario, one after the other: the counters carry one at a time.
pub(super) async fn run() -> Counts {
    let mut all = Counts::new();
    for n in PAGE_SIZES {
        all.insert(format!("pages-{n}"), export_of(n).await);
    }
    for x in LINK_SIZES {
        all.insert(format!("links-{x}x"), scan_of(x));
    }
    all
}
