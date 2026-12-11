//! Guards over the built site, run by `cargo xtask check` on `site/` as it is on disk. Each
//! catches a class of defect, not one instance, and has a planted red case in the tests:
//!
//! 1. a link to the markdown source of a page the site publishes, instead of the page;
//! 3. a paragraph or list item of prose that two pages both carry, outside the text a page
//!    quotes on purpose (marked `data-from`), and a landing sentence said twice there or
//!    said on another page too;
//! 3. also a page naming an `/assets/` file without its build's `?v=`, which a browser would
//!    keep a year past the next build (the absolute link preview excepted);
//! 4. a page with too little text, or no section, to be worth its link;
//! 6. a fenced block in a language that is meant to be drawn, shown as source;
//! 7. a page without a title, a meta description or the shared bar, main and footer;
//! 8. a docs page missing from the docs index, the docs list or the previous and next chain;
//! 11. a docs page that does not open with its title and then a lead paragraph;
//! 12. a page that does not preload the body face, which is `font-display:optional` and sets
//!     the bar: without the preload the first page paints the stand-in and the next one the
//!     real face, so bar items change width between pages.
//!
//! 9. a page over its kind's byte budget (landing, docs with the legal pages, other), the
//!    budgets in the `[counts]` of `ratchet.toml` that only fall, so an unminified inline SVG
//!    or a pasted blob fails.
//!
//! 10. a page over its kind's request budget (`site_requests_*`): the stylesheets, scripts and
//!     images it loads at once. A byte budget lets a page add a second stylesheet or an eager
//!     image so long as it is small; this one does not.
//!
//! Guard 2 (a dead internal link or anchor) is `disk::dead_links`, and guard 5 (sideways scroll
//! at 390 px) is the `site-bar` browser check, which measures it in a real browser.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::site::attrs;

/// The fewest words a page's main text needs, outside its navigation.
const MIN_WORDS: usize = 60;
/// The shortest prose that counts as repeated: shorter lines (a label, a link) may repeat.
const MIN_REPEAT: usize = 60;
/// Fenced languages that stand for a picture, which the site draws or must not show raw.
const DRAWN: [&str; 6] = ["mermaid", "dot", "graphviz", "plantuml", "math", "latex"];

/// What the guards need to know about the site besides its pages.
pub(super) struct Facts<'a> {
    /// The repository's web URL, the prefix of a `/blob/main/` link.
    pub repo: &'a str,
    /// Every repository file the site publishes as a page, by its path.
    pub published: BTreeSet<String>,
    /// The docs pages in index order, as site paths (`docs/cli/`).
    pub docs: Vec<String>,
    /// The byte budget of each page kind, from the ratchet registry.
    pub budgets: Budgets,
}

/// The most raw bytes a built page of each kind may weigh.
pub(super) struct Budgets {
    pub landing: usize,
    pub docs: usize,
    pub other: usize,
    pub req_landing: usize,
    pub req_docs: usize,
    pub req_other: usize,
}

impl Budgets {
    /// The `site_bytes_*` counts of a ratchet registry, `None` when one is missing.
    pub(super) fn parse(registry: &str) -> Option<Self> {
        let get = |name: &str| {
            registry
                .lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix(" = ")?.trim().parse().ok())
        };
        Some(Self {
            landing: get("site_bytes_landing")?,
            docs: get("site_bytes_docs")?,
            other: get("site_bytes_other")?,
            req_landing: get("site_requests_landing")?,
            req_docs: get("site_requests_docs")?,
            req_other: get("site_requests_other")?,
        })
    }
}

/// Every problem the guards find on `pages`, each as one line.
pub(super) fn problems(pages: &BTreeMap<String, String>, facts: &Facts) -> Vec<String> {
    // A page is fitted to the line width, so a tag may break before an attribute. The guards
    // read each tag as if on one line.
    let joined: BTreeMap<String, String> =
        pages.iter().map(|(p, h)| (p.clone(), h.replace("\n ", " "))).collect();
    let pages = &joined;
    let mut bad = Vec::new();
    bad.extend(markdown_links(pages, facts));
    bad.extend(repeated_prose(pages));
    bad.extend(landing_repeats(pages));
    bad.extend(unversioned_assets(pages));
    bad.extend(thin_pages(pages));
    bad.extend(raw_drawings(pages));
    bad.extend(missing_head_or_frame(pages));
    bad.extend(orphan_docs(pages, facts));
    bad.extend(docs_open_with_title_and_lead(pages));
    bad.extend(unpreloaded_faces(pages));
    bad.extend(over_budget(pages, &facts.budgets));
    bad.extend(over_requests(pages, &facts.budgets));
    bad
}

/// The text between the first `<open` and the matching close of `tag`, or "".
fn inside<'a>(html: &'a str, open: &str, close: &str) -> &'a str {
    html.split_once(open).and_then(|(_, r)| r.split_once(close)).map_or("", |(m, _)| m)
}

/// `html` without its tags, entities left as they are, whitespace collapsed.
fn text(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => {
                tag = false;
                out.push(' ');
            }
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The page's main, without the parts that navigate (menus, previous and next) and without
/// the text it quotes from another page (`data-from`).
fn own_main(html: &str) -> String {
    // Past the `<main ...>` tag itself, so its attributes never count as text.
    let open = inside(html, "<main", "</main>");
    let mut main = open.split_once('>').map_or("", |m| m.1).to_owned();
    // The menus come first in main, right before the page's own text.
    if let Some(at) = main.find("<div class=\"menus\"") {
        let end = main[at..].find("<h1").map_or(main.len(), |e| at + e);
        main.replace_range(at..end, "");
    }
    if let Some(at) = main.find("<nav class=\"pager\"") {
        let end = main[at..].find("</nav>").map_or(main.len(), |e| at + e + "</nav>".len());
        main.replace_range(at..end, "");
    }
    while let Some(at) = main.find(" data-from=\"") {
        let start = main[..at].rfind('<').unwrap_or(at);
        let name: String =
            main[start + 1..].chars().take_while(char::is_ascii_alphanumeric).collect();
        let close = format!("</{name}>");
        let end = main[at..].find(&close).map_or(main.len(), |e| at + e + close.len());
        main.replace_range(start..end, "");
    }
    main
}

/// Guard 1: a link to `{repo}/blob/main/X.md` or a relative `X.md` where X is a page of the
/// site. The footer's edit link (`class="edit"`) is the one way to reach the source: `/edit/main/`
/// on a written page, `/blob/main/` labelled as the source view on a generated one.
fn markdown_links(pages: &BTreeMap<String, String>, facts: &Facts) -> Vec<String> {
    let blob = format!("{}/blob/main/", facts.repo);
    let mut bad = Vec::new();
    for (path, html) in pages {
        let html = html.replace("<a class=\"edit\" href=", "<a class=\"edit\" data-href=");
        for href in attrs(&html, "href") {
            let file = href.split('#').next().unwrap_or("");
            let rel = file.strip_prefix(&blob).unwrap_or(file);
            let local = !rel.contains("://");
            if local
                && Path::new(rel).extension().is_some_and(|e| e.eq_ignore_ascii_case("md"))
                && facts.published.contains(rel)
            {
                bad.push(format!(
                    "{path}: {href} links the markdown of a page the site has; link the page"
                ));
            }
        }
    }
    bad
}

/// Guard 3b: a sentence of the landing page that the landing page says twice, or that another
/// page also says. Paragraphs are compared whole by guard 3, so a repeat inside a longer one
/// slips through there. Here the landing's own text is split into sentences.
fn landing_repeats(pages: &BTreeMap<String, String>) -> Vec<String> {
    let Some(home) = pages.get("index.html") else {
        return Vec::new();
    };
    let others: String = pages
        .iter()
        .filter(|(p, _)| p.as_str() != "index.html")
        .flat_map(|(_, h)| prose(&own_main(h)))
        .collect::<Vec<_>>()
        .join(" ");
    let mut seen = BTreeSet::new();
    let mut bad = Vec::new();
    for s in prose(&own_main(home)).iter().flat_map(|p| sentences(p)) {
        if s.chars().count() < MIN_REPEAT {
            continue;
        }
        if !seen.insert(s.clone()) {
            bad.push(format!("index.html: says twice: \"{s}\""));
        } else if others.contains(&s) {
            bad.push(format!("index.html: another page also says: \"{s}\""));
        }
    }
    bad
}

/// The paragraphs and list items of a page's main, as plain text.
fn prose(main: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (open, close) in [("<p", "</p>"), ("<li", "</li>")] {
        for chunk in main.split(open).skip(1) {
            // `<p` and `<li` also start `<pre`, `<path` and `<link`, which are not prose.
            if !chunk.starts_with(['>', ' ']) {
                continue;
            }
            let body = chunk.split_once('>').map_or("", |(_, b)| b);
            out.push(text(body.split(close).next().unwrap_or("")));
        }
    }
    out
}

/// The sentences of plain text: split after `.`, `?` or `!` followed by a space.
fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if matches!(c, '.' | '?' | '!') && text[i + 1..].starts_with(' ') {
            out.push(text[start..=i].trim().to_owned());
            start = i + 1;
        }
    }
    out.push(text[start..].trim().to_owned());
    out.retain(|s| !s.is_empty());
    out
}

/// Guard 3c: an `href`, `src` or `srcset` entry under `/assets/` with no `?v=`.
fn unversioned_assets(pages: &BTreeMap<String, String>) -> Vec<String> {
    let mut bad = Vec::new();
    for (path, html) in pages {
        for attr in ["href", "src", "srcset"] {
            // A srcset lists `url width` pairs, each checked.
            for url in attrs(html, attr).into_iter().flat_map(|v| v.split(", ")) {
                let url = url.split(' ').next().unwrap_or(url);
                if url.starts_with("/assets/") && !url.contains("?v=") {
                    bad.push(format!("{path}: {url} has no ?v="));
                }
            }
        }
    }
    bad
}

/// Guard 3: prose of `MIN_REPEAT` characters or more that two pages both carry.
fn repeated_prose(pages: &BTreeMap<String, String>) -> Vec<String> {
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    let mut bad = Vec::new();
    for (path, html) in pages {
        let mut on_page = BTreeSet::new();
        for line in prose(&own_main(html)) {
            if line.chars().count() >= MIN_REPEAT && on_page.insert(line.clone()) {
                match seen.get(&line) {
                    Some(first) => bad.push(format!(
                        "{path}: repeats prose of {first}: \"{}\"",
                        line.chars().take(60).collect::<String>()
                    )),
                    None => {
                        seen.insert(line, path);
                    }
                }
            }
        }
    }
    bad
}

/// Guard 4: a page whose own text is under `MIN_WORDS` words or that has no h2. The 404 is a
/// signpost and exempt.
fn thin_pages(pages: &BTreeMap<String, String>) -> Vec<String> {
    let mut bad = Vec::new();
    for (path, html) in pages.iter().filter(|p| p.0 != "404.html") {
        let main = own_main(html);
        let words = text(&main).split_whitespace().count();
        if words < MIN_WORDS || !main.contains("<h2") {
            bad.push(format!(
                "{path}: {words} words and {} h2, too thin for a page",
                main.matches("<h2").count()
            ));
        }
    }
    bad
}

/// What a page weighs against its budget: every byte sent, head markup included.
const fn weight(html: &str) -> usize {
    html.len()
}

/// The budget a page counts against. The legal pages are prose like the docs and weigh the
/// same, so they share the docs budget instead of widening the one for everything else.
pub(super) fn budget_kind(path: &str) -> &'static str {
    if path == "index.html" {
        "landing"
    } else if path.starts_with("docs/") || path.starts_with("legal/") {
        "docs"
    } else {
        "other"
    }
}

/// Guard 9: a page heavier than its kind's budget.
fn over_budget(pages: &BTreeMap<String, String>, budgets: &Budgets) -> Vec<String> {
    let mut bad = Vec::new();
    for (path, html) in pages {
        if path.starts_with("changelog/") {
            continue;
        }
        let (kind, max) = match budget_kind(path) {
            "landing" => ("landing", budgets.landing),
            "docs" => ("docs", budgets.docs),
            _ => ("other", budgets.other),
        };
        let size = weight(html);
        if size > max {
            bad.push(format!("{path}: {size} bytes, over the {kind} budget of {max}"));
        }
    }
    bad
}

/// The files a page fetches on load: stylesheets, scripts and images not marked lazy.
fn requests(html: &str) -> usize {
    let tag = |open: &str| html.matches(open).count();
    let eager = html
        .split("<img ")
        .skip(1)
        .filter(|t| !t.split('>').next().unwrap_or("").contains("loading=\"lazy\""))
        .count();
    tag("<link rel=\"stylesheet\"") + tag("<script src=") + eager
}

/// Guard 12: a page that leaves out the preload of the face the bar is set in. The title face
/// is not in the bar and is left out to keep a page inside its byte budget.
fn unpreloaded_faces(pages: &BTreeMap<String, String>) -> Vec<String> {
    const FACE: &str = "bricolage-grotesque";
    let want = format!("rel=\"preload\" href=\"/assets/fonts/{FACE}/");
    pages
        .iter()
        .filter(|(_, html)| !html.contains(&want))
        .map(|(path, _)| format!("{path}: no preload of the {FACE} face"))
        .collect()
}

/// Guard 10: a page over its kind's request budget.
fn over_requests(pages: &BTreeMap<String, String>, budgets: &Budgets) -> Vec<String> {
    let mut bad = Vec::new();
    for (path, html) in pages {
        if path.starts_with("changelog/") {
            continue;
        }
        let (kind, max) = match budget_kind(path) {
            "landing" => ("landing", budgets.req_landing),
            "docs" => ("docs", budgets.req_docs),
            _ => ("other", budgets.req_other),
        };
        let n = requests(&html.replace("\n ", " "));
        if n > max {
            bad.push(format!("{path}: {n} requests, over the {kind} budget of {max}"));
        }
    }
    bad
}

/// Guard 6: a code block in a language meant to be drawn.
fn raw_drawings(pages: &BTreeMap<String, String>) -> Vec<String> {
    let mut bad = Vec::new();
    for (path, html) in pages {
        for lang in DRAWN {
            if html.contains(&format!("data-lang=\"{lang}\"")) {
                bad.push(format!("{path}: a {lang} block shows as source; draw it at build"));
            }
        }
    }
    bad
}

/// Guard 7: a page without a `<title>`, a meta description of a sentence, or the shared frame.
fn missing_head_or_frame(pages: &BTreeMap<String, String>) -> Vec<String> {
    let mut bad = Vec::new();
    for (path, html) in pages {
        let title = text(inside(html, "<title>", "</title>"));
        let desc = html
            .split_once("<meta name=\"description\" content=\"")
            .and_then(|(_, r)| r.split_once('"'))
            .map_or("", |(d, _)| d);
        if title.is_empty() {
            bad.push(format!("{path}: no title"));
        }
        if desc.split_whitespace().count() < 4 {
            bad.push(format!("{path}: no meta description of a sentence"));
        }
        for part in ["<header class=\"top\">", "<main id=\"main\"", "<footer>"] {
            if html.matches(part).count() != 1 {
                bad.push(format!("{path}: not exactly one {part}"));
            }
        }
    }
    bad
}

/// Guard 8: a docs page the docs index does not link, the docs list beside it does not list,
/// or the previous and next chain from the first page does not reach in index order.
fn orphan_docs(pages: &BTreeMap<String, String>, facts: &Facts) -> Vec<String> {
    let mut bad = Vec::new();
    let index = pages.get("docs/index.html").map_or("", String::as_str);
    let built: Vec<&str> = pages
        .keys()
        .filter_map(|p| p.strip_suffix("index.html"))
        .filter(|p| p.starts_with("docs/") && *p != "docs/")
        .collect();
    for page in &built {
        if !facts.docs.iter().any(|d| d == page) {
            bad.push(format!("{page}: a docs page the docs index does not list"));
        }
    }
    for doc in &facts.docs {
        let href = format!("href=\"/{doc}\"");
        if !index.contains(&href) {
            bad.push(format!("docs/index.html: does not link /{doc}"));
        }
        let html = pages.get(&format!("{doc}index.html")).map_or("", String::as_str);
        let list = inside(html, "<nav class=\"pop\" aria-label=\"Docs\"", "</nav>");
        for other in &facts.docs {
            if !list.contains(&format!("href=\"/{other}\"")) {
                bad.push(format!("{doc}: the docs list leaves out /{other}"));
            }
        }
    }
    // Walk next from the first page: it must visit every docs page, in index order.
    let mut walked = Vec::new();
    let mut at = facts.docs.first().cloned();
    while let Some(doc) = at.take() {
        if walked.contains(&doc) || walked.len() > facts.docs.len() {
            break;
        }
        let html = pages.get(&format!("{doc}index.html")).map_or("", String::as_str);
        walked.push(doc);
        let nav = inside(html, "<nav class=\"pager\"", "</nav>");
        at = nav
            .split("<a class=\"next\" href=\"/")
            .nth(1)
            .and_then(|r| r.split_once('"'))
            .map(|(h, _)| h.to_owned());
    }
    if walked != facts.docs {
        bad.push(format!(
            "the previous and next chain is {walked:?}, not the docs index order {:?}",
            facts.docs
        ));
    }
    bad
}

/// Guard 11: a docs page whose main does not open with its title and then a lead paragraph.
/// Catches a document whose source opens with something the site renders raw (a skill file's
/// front matter as a rule and a heading of keys) and one that jumps from the title straight to
/// a section or a generated block.
pub(super) fn docs_open_with_title_and_lead(pages: &BTreeMap<String, String>) -> Vec<String> {
    let mut bad = Vec::new();
    for (path, html) in pages {
        if !path.starts_with("docs/") || path == "docs/index.html" {
            continue;
        }
        // The menus come first on a narrow screen: own_main drops them, then the title.
        let main = own_main(html);
        let Some((before, after)) = main.split_once("<h1") else {
            bad.push(format!("{path}: no title in the main column"));
            continue;
        };
        if before.contains("<hr") || before.contains("<h2") || before.contains("<p") {
            bad.push(format!("{path}: something comes before the title"));
            continue;
        }
        let mut lead = after.split_once("</h1>").map_or("", |(_, a)| a).trim_start();
        while let Some(rest) = lead.strip_prefix("<!--") {
            lead = rest.split_once("-->").map_or("", |(_, a)| a).trim_start();
        }
        if !lead.starts_with("<p") {
            bad.push(format!("{path}: no lead paragraph right after the title"));
        }
    }
    bad
}

#[cfg(test)]
mod tests;
