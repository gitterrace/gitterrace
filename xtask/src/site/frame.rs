//! The frame every page of the site shares, the kit's (`contract/frame.md` in the kit copy),
//! from `templates/page.html` and `templates/footer.html`: the policy and the kit's theme script
//! in the head, the bar, the frame's rows (docs list, text, "On this page", footer) and the kit's
//! outline script. The landing page, the docs, the changelog, the legal pages and the 404 all go
//! through [`page`], so none can drift from the others.

use askama::Template;

use crate::site::{bar, csp_hash};

/// The kit's head script, inlined byte for byte: the policy names its hash.
pub(crate) const THEME_JS: &str = include_str!("../../../vendor/schwarzwald/kit/site/theme.js");
/// The kit's body script (outline, menus, Copy, the theme picker, search), inlined byte for byte.
pub(crate) const OUTLINE_JS: &str = include_str!("../../../vendor/schwarzwald/kit/site/outline.js");
/// The kit's landing script (the carousel's views), inlined byte for byte inside the landing's
/// `main`: the policy names its hash.
pub(crate) const LANDING_JS: &str = include_str!("../../../vendor/schwarzwald/kit/site/landing.js");
/// The kit's Content-Security-Policy, the catalogue the page and header policies narrow.
pub(crate) const CSP: &str = include_str!("../../../vendor/schwarzwald/kit/site/csp.txt");
/// The site's default theme, on `<html data-theme>` until the visitor picks another.
pub(crate) const THEME: &str = "kandel";
/// The kit's four themes as (id, name), the footer picker's buttons.
const THEMES: [(&str, &str); 4] = [
    ("kandel", "Kandel"),
    ("elz", "Elz"),
    ("hochburg", "Hochburg"),
    ("schauinsland", "Schauinsland"),
];
/// The body face the bar is set in, preloaded on every page (guard 12).
pub(crate) const FACE: &str = "bricolage-grotesque/bricolage-grotesque-latin-wght-normal.woff2";

/// What a page shows, the parts only it has. Every HTML value is markup the site built.
#[derive(Default)]
pub(crate) struct Body<'a> {
    /// The `<title>`, without the site name, which the frame appends. Empty on the landing
    /// page, whose title is the name alone.
    pub title: &'a str,
    /// The meta description: one sentence of what the page covers.
    pub desc: &'a str,
    /// The site path, `docs/cli/`, empty for the home page.
    pub path: &'a str,
    /// A mono label above the h1 (the legal pages name what they are), empty for none.
    pub kicker: &'a str,
    /// The page's own markup, its h1 first.
    pub inner: &'a str,
    /// The "On this page" menu above the text on a narrow screen, empty off the docs.
    pub menus: &'a str,
    /// Previous and next at the end of a docs page, empty off the docs.
    pub pager: &'a str,
    /// The "On this page" rail, empty off the docs.
    pub rail: &'a str,
    /// A docs page's source file and whether it is generated, for the footer's edit link.
    pub edit: Option<(&'a str, bool)>,
    /// Keep the page out of search results (the 404).
    pub noindex: bool,
    /// The site path of the page's markdown twin, empty for none.
    pub md: &'a str,
    /// Extra markup for the head, built by the site (a JSON-LD block), empty for none.
    pub head: &'a str,
}

/// The site-wide facts the frame needs.
pub(crate) struct Site<'a> {
    pub home: &'a str,
    pub repo: &'a str,
    pub name: &'a str,
    pub demo: &'a str,
    pub license: &'a str,
    pub version: &'a str,
    /// Where the footer's version links: its changelog release, or the page.
    pub version_href: &'a str,
    /// The one line of what the product is, under its name in the footer.
    pub line: &'a str,
    /// The docs list's groups, every docs page in index order, for the bar on every page.
    pub docs_list: &'a str,
}

#[derive(Template)]
#[template(path = "page.html")]
struct Page<'a> {
    title: &'a str,
    desc: &'a str,
    home: &'a str,
    path: &'a str,
    name: &'a str,
    noindex: bool,
    md: &'a str,
    head: &'a str,
    theme: &'a str,
    csp: &'a str,
    theme_js: &'a str,
    face: &'a str,
    kind: &'a str,
    bar: &'a str,
    menus: &'a str,
    kicker: &'a str,
    inner: &'a str,
    pager: &'a str,
    rail: &'a str,
    footer: &'a str,
    outline_js: &'a str,
}

#[derive(Template)]
#[template(path = "footer.html")]
struct Footer<'a> {
    name: &'a str,
    line: &'a str,
    repo: &'a str,
    themes: [(&'a str, &'a str); 4],
    legal: Vec<(String, &'a str)>,
    license: &'a str,
    version: &'a str,
    version_href: &'a str,
    edit: &'a str,
    generated: bool,
}

/// The footer of every page: the shared links, then a docs page's source.
pub(crate) fn footer(site: &Site, edit: Option<(&str, bool)>) -> String {
    // The kit's Legal column: the policies in the order it names them, then Support.
    let mut legal: Vec<(String, &str)> = ["Privacy", "Terms", "Imprint"]
        .iter()
        .filter_map(|want| crate::docs_index::LEGAL.iter().find(|(_, label)| label == want))
        .map(|(rel, label)| (format!("/{}", crate::site::docs::legal_path(rel)), *label))
        .collect();
    legal.push((format!("mailto:{}", crate::site::SUPPORT_EMAIL), "Support"));
    let mut out = Footer {
        name: site.name,
        line: site.line,
        repo: site.repo,
        themes: THEMES,
        legal,
        license: site.license,
        version: site.version,
        version_href: site.version_href,
        edit: edit.map_or("", |e| e.0),
        generated: edit.is_some_and(|e| e.1),
    }
    .render()
    .unwrap_or_default();
    out.push('\n');
    out
}

/// The hashes of the inline scripts `html` runs. A data block (JSON-LD) never runs, and a script
/// with a src is no inline one.
fn carried(html: &str) -> Vec<String> {
    html.split("<script")
        .skip(1)
        .filter_map(|chunk| {
            let (tag, rest) = chunk.split_once('>')?;
            let inline = !tag.contains("src=") && !tag.contains("application/ld+json");
            inline.then(|| csp_hash(rest.split("</script>").next().unwrap_or("")))
        })
        .collect()
}

/// The kit's policy with `script-src` keeping only the `carried` hashes, in `csp.txt` order,
/// and `frame-ancestors` only in a `header` (a meta ignores it).
fn narrowed(carried: &[String], header: bool) -> String {
    CSP.trim()
        .split("; ")
        .filter(|d| header || !d.starts_with("frame-ancestors"))
        .map(|d| {
            d.strip_prefix("script-src ").map_or_else(
                || d.to_owned(),
                |srcs| {
                    let kept: Vec<&str> = srcs
                        .split(' ')
                        .filter(|w| !w.starts_with("'sha256-") || carried.iter().any(|c| c == w))
                        .collect();
                    let list = if kept.is_empty() { "'none'".to_owned() } else { kept.join(" ") };
                    format!("script-src {list}")
                },
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The policy as one page's meta carries it: the kit's without `frame-ancestors`, its
/// `script-src` keeping only the hashes of the inline scripts `html` runs (landing.js only on
/// the landing, viewer.js only beside shots).
pub(crate) fn meta_policy(html: &str) -> String {
    narrowed(&carried(html), false)
}

/// The host header's policy: the kit's (`frame-ancestors` kept) with `script-src` keeping the
/// hashes some page carries, the union of the page policies, as the kit's
/// `site-frame.py --header-policy` prints it. No header admits a script no page has.
pub(crate) fn header_policy<'a>(pages: impl IntoIterator<Item = &'a str>) -> String {
    let all: Vec<String> = pages.into_iter().flat_map(carried).collect();
    narrowed(&all, true)
}

/// The frame's page kind of `body`: the home page is the landing, a page with the outline rail a
/// doc, one of groups a list, and every other page (changelog, legal, 404) plain.
fn kind(body: &Body) -> &'static str {
    if body.path.is_empty() {
        "landing"
    } else if !body.rail.is_empty() {
        "doc"
    } else if body.inner.contains("<div class=\"groups\">") {
        "list"
    } else {
        "plain"
    }
}

/// A whole page in the shared frame.
pub(crate) fn page(site: &Site, body: &Body) -> String {
    let title = if body.title.is_empty() {
        site.name.to_owned()
    } else {
        format!("{} - {}", body.title, site.name)
    };
    let mut out = render(site, body, &title, "");
    let csp = meta_policy(&out);
    out = render(site, body, &title, &csp);
    out.push('\n');
    // The page is a committed source file, held to the line width like the rest.
    crate::site::fit::fit(&out)
}

/// The page with `csp` as its meta policy.
fn render(site: &Site, body: &Body, title: &str, csp: &str) -> String {
    Page {
        title,
        desc: body.desc,
        home: site.home,
        path: body.path,
        name: site.name,
        noindex: body.noindex,
        md: body.md,
        head: body.head,
        theme: THEME,
        csp,
        theme_js: THEME_JS,
        face: FACE,
        kind: kind(body),
        bar: &bar::bar(
            site.name,
            site.repo,
            site.demo,
            site.docs_list,
            body.path.starts_with("docs/"),
        ),
        menus: body.menus,
        kicker: body.kicker,
        inner: body.inner,
        pager: body.pager,
        rail: body.rail,
        footer: &footer(site, body.edit),
        outline_js: OUTLINE_JS,
    }
    .render()
    .unwrap_or_default()
}

/// `html` with its tags packed into lines at most 100 wide. A line breaks only between a `>`
/// and an opening `<`, where no whitespace is added and none is lost, so a closing tag stays on
/// the line of what it closes. Lists the site builds in one go (the docs list, the menus) stay
/// short and within the line width the pages are held to. One run without such a break point
/// that is wider than 100 is left whole.
pub(crate) fn pack(html: &str) -> String {
    let mut out = String::new();
    let mut line = 0;
    let mut rest = html;
    while !rest.is_empty() {
        // The next run ends before the first `<` that opens a tag right after a `>`.
        let end = rest
            .match_indices("><")
            .map(|(i, _)| i + 1)
            .find(|&i| !rest[i..].starts_with("</"))
            .unwrap_or(rest.len());
        let (run, tail) = rest.split_at(end);
        let n = run.chars().count();
        if line > 0 && line + n > 100 {
            out.push('\n');
            line = 0;
        }
        out.push_str(run);
        line += n;
        rest = tail;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    fn site() -> Site<'static> {
        Site {
            home: "https://h.example",
            repo: "https://github.com/o/r",
            name: "r",
            demo: "",
            license: "MIT",
            version: "0.1.0",
            version_href: "changelog/",
            line: "One line.",
            docs_list: "",
        }
    }

    #[test]
    fn every_page_gets_the_same_footer_and_a_docs_page_adds_its_edit_link() {
        let plain = footer(&site(), None);
        let written = footer(&site(), Some(("docs/why.md", false)));
        let generated = footer(&site(), Some(("docs/cli.md", true)));
        let legal = |f: &str| f.split_once("<div class=\"col legal\">").map(|x| x.1.to_owned());
        assert_eq!(legal(&plain), legal(&written), "{plain}\n{written}");
        assert!(!plain.contains("class=\"edit\""), "{plain}");
        assert!(written.contains("/edit/main/docs/why.md\">Edit this page"), "{written}");
        assert!(generated.contains("/blob/main/docs/cli.md\">View page source"), "{generated}");
        // Legal is last: the policies the kit names, then Support, each with a real target.
        let col = legal(&plain).unwrap_or_default();
        let (privacy, imprint, support) =
            (col.find(">Privacy<"), col.find(">Imprint<"), col.find(">Support<"));
        assert!(
            privacy.is_some()
                && privacy < imprint
                && imprint < support
                && col.contains("href=\"mailto:"),
            "{col}"
        );
        assert_eq!(plain.matches("data-pick=").count(), 4, "{plain}");
    }

    #[test]
    fn the_page_carries_the_kit_policy_and_scripts_and_its_kind() {
        let body = Body { title: "t", path: "x/", inner: "<h1>x</h1>", ..Body::default() };
        let p = page(&site(), &body);
        assert!(p.contains(&format!("content=\"{}\">", meta_policy(&p))), "{p}");
        assert!(!meta_policy(&p).contains("frame-ancestors") && CSP.contains("frame-ancestors"));
        assert_eq!(p.matches(&format!("<script>{THEME_JS}</script>")).count(), 1, "{p}");
        let end = format!("<script>{OUTLINE_JS}</script>\n</body>\n</html>\n");
        assert!(p.ends_with(&end), "{p}");
        assert!(p.contains("<body data-kind=\"plain\">") && p.contains("data-theme=\"kandel\""));
        let home = page(&site(), &Body { inner: "<h1>x</h1>", ..Body::default() });
        assert!(home.contains("<body data-kind=\"landing\">"), "{home}");
    }

    #[test]
    fn a_page_lists_only_the_hashes_of_the_scripts_it_carries() {
        let landing = crate::site::csp_hash(LANDING_JS);
        assert!(CSP.contains(&landing), "the kit policy names landing.js");
        let plain = page(&site(), &Body { path: "x/", inner: "<h1>x</h1>", ..Body::default() });
        let meta = |p: &str| {
            let at = p.find("Content-Security-Policy\" content=\"").unwrap_or(0);
            p[at..].split('"').nth(2).unwrap_or("").to_owned()
        };
        let policy = meta(&plain);
        assert!(!policy.contains(&landing), "{policy}");
        assert!(policy.contains(&crate::site::csp_hash(THEME_JS)), "{policy}");
        assert!(policy.contains(&crate::site::csp_hash(OUTLINE_JS)), "{policy}");
        assert!(!policy.contains("frame-ancestors"), "{policy}");
        let inner = format!("<h1>x</h1><script>{LANDING_JS}</script>");
        let home = page(&site(), &Body { inner: &inner, ..Body::default() });
        assert!(meta(&home).contains(&landing), "{home}");
    }

    #[test]
    fn values_are_escaped_and_the_title_carries_the_name() {
        let p = page(
            &site(),
            &Body { title: "a<b", desc: "d\"e", inner: "<h1>x</h1>", ..Body::default() },
        );
        assert!(!p.contains("a<b") && p.contains(" - r</title>"), "{p}");
        assert!(!p.contains("d\"e"), "{p}");
        assert!(p.contains("<h1>x</h1>"), "{p}");
    }

    #[test]
    fn packing_breaks_only_between_tags_and_keeps_the_width() {
        let list = (0..30).fold(String::new(), |mut s, i| {
            let _ = write!(s, "<li><a href=\"/{i}/\">Item {i}</a></li>");
            s
        });
        let packed = pack(&list);
        assert_eq!(packed.replace('\n', ""), list);
        assert!(packed.lines().all(|l| l.chars().count() <= 100), "{packed}");
        assert!(
            packed.lines().skip(1).all(|l| l.starts_with('<') && !l.starts_with("</")),
            "{packed}"
        );
    }
}
