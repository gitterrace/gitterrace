//! Making an exported page work from disk: a `file://` URL has no site root, so a link written
//! as `/static/app.css` points at the filesystem root and the page opens blank. Every
//! same-origin absolute link is rewritten relative to the page that carries it, and a link to
//! a page names its `index.html`, because a file URL does not serve a folder's index.

use std::ops::Range;

use gitterrace_types::work::{self, Counter};

/// Paths that are files as exported, not pages: they take no `index.html`. Matched after the
/// `/r/<name>` prefix of a multi-repository export, where every repository's raw files sit.
const FILE_PREFIXES: [&str; 3] = ["/static/", "/raw/", "/snapshot.css"];

/// `body` of the page exported at `path`, with its root-relative links made relative.
/// `is_page` is true for HTML (written as `<path>/index.html`), false for a stylesheet.
pub(super) fn relativize(body: &str, path: &str, is_page: bool) -> String {
    let segments = path.split('/').filter(|s| !s.is_empty()).count();
    let ups = if is_page { segments } else { segments.saturating_sub(1) };
    let up = "../".repeat(ups);
    let mut out = String::with_capacity(body.len() + body.len() / 8);
    let mut done = 0;
    for span in link_spans(body, &MARKERS) {
        out.push_str(&body[done..span.start]);
        let raw = &body[span.clone()];
        if is_site_path(raw) {
            out.push_str(&rewrite(raw, &up));
        } else {
            out.push_str(raw);
        }
        done = span.end;
    }
    out.push_str(&body[done..]);
    out
}

/// What opens a link value in a rendered page. A `srcset` holds one URL: the renderer drops a
/// candidate list (see `markdown.rs`).
pub(super) const MARKERS: [&str; 4] = ["href=\"", "src=\"", "srcset=\"", "url("];

/// The value after each of `markers`, in page order, without its quotes: the byte range of
/// every `href="..."`, `src="..."`, `srcset="..."` and `url(...)` target. One pass over the page:
/// each marker's next hit is kept and searched again only once the scan passes it, so a marker
/// the page never holds costs one search, not one per link.
pub(super) fn link_spans<'a>(
    html: &'a str,
    markers: &'a [&'static str],
) -> impl Iterator<Item = Range<usize>> + 'a {
    work::bump(Counter::BytesScanned, html.len() as u64);
    let mut next = Hits::new(html, markers);
    std::iter::from_fn(move || {
        let (at, marker) = next.first()?;
        let value = at + marker.len();
        // `url('x')` opens with a quote of its own.
        let quoted = &html[value..];
        let start = value + quoted.len() - quoted.trim_start_matches(['"', '\'']).len();
        let end = html[start..].find(['"', ')', '\'']).map_or(html.len(), |e| start + e);
        work::bump(Counter::LinkScanSteps, (end - start + 1) as u64);
        next.skip_to(end);
        Some(start..end)
    })
}

/// The next hit of each needle at or after a moving position in `hay`. A needle is searched
/// again only when the position passes its hit, so a scan is linear in the page per needle.
pub(super) struct Hits<'a> {
    hay: &'a str,
    needles: &'a [&'static str],
    at: Vec<Option<usize>>,
}

impl<'a> Hits<'a> {
    pub(super) fn new(hay: &'a str, needles: &'a [&'static str]) -> Self {
        let at = needles.iter().map(|n| find_counted(hay, 0, n)).collect();
        Self { hay, needles, at }
    }

    /// The earliest hit and its needle.
    pub(super) fn first(&self) -> Option<(usize, &'static str)> {
        self.at
            .iter()
            .zip(self.needles)
            .filter_map(|(a, n)| a.map(|a| (a, *n)))
            .min_by_key(|(a, _)| *a)
    }

    /// Drops every hit before `pos`, finding that needle's next one from `pos` on.
    pub(super) fn skip_to(&mut self, pos: usize) {
        for (a, n) in self.at.iter_mut().zip(self.needles) {
            if a.is_some_and(|a| a < pos) {
                *a = find_counted(self.hay, pos, n);
            }
        }
    }
}

/// The first `needle` in `hay` at or after `pos`. Counts the bytes the search examined as link
/// scan steps, so a page read again counts again.
fn find_counted(hay: &str, pos: usize, needle: &str) -> Option<usize> {
    let rest = hay.get(pos..)?;
    let hit = rest.find(needle);
    let steps = hit.map_or(rest.len(), |i| i + needle.len());
    work::bump(Counter::LinkScanSteps, steps as u64);
    hit.map(|i| pos + i)
}

/// A link to this site: rooted, and not a `//host` one.
pub(super) fn is_site_path(raw: &str) -> bool {
    raw.starts_with('/') && !raw.starts_with("//")
}

/// `path` inside its repository: the `/r/<name>` prefix of a multi-repository export removed.
pub(super) fn repo_local(path: &str) -> &str {
    path.strip_prefix("/r/").and_then(|r| r.find('/').map(|i| &r[i..])).unwrap_or(path)
}

fn rewrite(raw: &str, up: &str) -> String {
    let cut = raw.find(['?', '#']).unwrap_or(raw.len());
    let (path, tail) = raw.split_at(cut);
    let is_file = FILE_PREFIXES.iter().any(|p| repo_local(path).starts_with(p));
    let local = path.trim_start_matches('/');
    let rel = if is_file {
        format!("{up}{local}")
    } else if local.is_empty() {
        format!("{up}index.html")
    } else {
        format!("{up}{}/index.html", local.trim_end_matches('/'))
    };
    // A page at the root with nothing to climb still needs a path that is not a bare name
    // starting with a colon-bearing segment: `./` keeps it a relative path.
    let rel = if up.is_empty() { format!("./{rel}") } else { rel };
    format!("{rel}{tail}")
}

#[cfg(test)]
mod tests {
    use super::relativize;

    #[test]
    fn pages_and_assets_link_relative_to_the_page() {
        let html = concat!(
            r#"<link href="/static/app.css"><a href="/blob/HEAD/a.md#L2">a</a>"#,
            r#"<a href="/">h</a><a href="https://x.dev/">e</a><img src="/raw/HEAD/a.png">"#
        );
        assert_eq!(
            relativize(html, "/tree/HEAD", true),
            concat!(
                r#"<link href="../../static/app.css">"#,
                r#"<a href="../../blob/HEAD/a.md/index.html#L2">a</a>"#,
                r#"<a href="../../index.html">h</a><a href="https://x.dev/">e</a>"#,
                r#"<img src="../../raw/HEAD/a.png">"#
            )
        );
        assert_eq!(
            relativize(r#"<a href="/refs">r</a>"#, "/", true),
            r#"<a href="./refs/index.html">r</a>"#
        );
    }

    /// Class: a file under a repository prefix. Every file prefix must stay a file there too,
    /// in every link attribute, or the link names a page that does not exist and is dropped.
    #[test]
    fn files_under_a_repository_prefix_stay_files() {
        let html = concat!(
            r#"<img src="/r/a/raw/HEAD/l.webp"><source srcset="/r/a/raw/HEAD/d.webp">"#,
            r#"<a href="/r/a/raw/HEAD/x.png">x</a><a href="/r/raw/tree/HEAD">t</a>"#
        );
        assert_eq!(
            relativize(html, "/r/a/blob/HEAD/README.md", true),
            concat!(
                r#"<img src="../../../../../r/a/raw/HEAD/l.webp">"#,
                r#"<source srcset="../../../../../r/a/raw/HEAD/d.webp">"#,
                r#"<a href="../../../../../r/a/raw/HEAD/x.png">x</a>"#,
                r#"<a href="../../../../../r/raw/tree/HEAD/index.html">t</a>"#
            )
        );
    }

    /// Class: a scan that searches to the page end once per link. A page holds thousands of
    /// links and some markers none (`srcset`, `url(`), which made such a scan quadratic in the
    /// page: every link scanner of the export must stay linear.
    #[test]
    fn scanning_a_page_is_linear_in_its_links() {
        let n = 20_000;
        let page = "<a href=\"/p/x\">x</a>".repeat(n);
        let started = std::time::Instant::now();
        assert_eq!(super::link_spans(&page, &super::MARKERS).count(), n);
        let (_, dropped) = crate::export::unlink::unlink(&page, |_| true);
        assert_eq!(dropped, 0);
        // Linear takes about a millisecond; the quadratic scan took seconds at this size.
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn stylesheet_urls_are_relative_to_the_stylesheet() {
        assert_eq!(
            relativize("b{background:url('/static/vendor/f.woff2')}", "/static/app.css", false),
            "b{background:url('../static/vendor/f.woff2')}"
        );
    }
}
