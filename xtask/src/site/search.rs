//! Search, the kit's (`contract/frame.md`): `search/index.json`, one entry per page with a
//! markdown twin (title, path, group, its h2 ids and texts, its plain text), which the kit's
//! script loads on first input, and `search/`, the list page the bar's form submits to without
//! script.

use std::fmt::Write as _;

use anyhow::{Context as _, Result};
use serde_json::json;

use crate::out::Out;
use crate::site::frame::{Body, Site, page};
use crate::site::twins::Twin;
use crate::site::{at, docs::slug};

/// The site path of the search page.
const PATH: &str = "search/";

/// `search/index.json` and the `search/` page for the pages of `outs` that `twins` names.
pub(super) fn outs(site: &Site, outs: &[Out], twins: &[Twin]) -> Result<Vec<Out>> {
    let html_of = |path: &str| {
        let want = at(&format!("{path}index.html"));
        outs.iter().find_map(|o| match o {
            Out::File { path: p, body } if *p == want => Some(body.as_str()),
            _ => None,
        })
    };
    let mut index = Vec::new();
    for t in twins {
        let main = html_of(&t.path).map_or("", main_of);
        index.push(json!({
            "t": t.title,
            "u": format!("/{}", t.path),
            "g": t.group,
            "h": h2s(main),
            "x": text(main),
        }));
    }
    let json = serde_json::to_string(&index).context("search index")?;
    let html = page(
        site,
        &Body {
            title: "Search",
            desc: "Every page of the gitterrace documentation and the changelog, by group.",
            path: PATH,
            inner: &list(twins),
            noindex: true,
            ..Body::default()
        },
    );
    Ok(vec![
        Out::file(at(&format!("{PATH}index.json")), format!("{json}\n")),
        Out::file(at(&format!("{PATH}index.html")), html),
    ])
}

/// The search page's text: every page under its group, titles only, so no line repeats the
/// docs index.
fn list(twins: &[Twin]) -> String {
    let mut out = String::from(
        "<h1>Search</h1>\n<p class=\"lead\">Every page of the documentation and the changelog, \
         by group. With script the field in the bar searches titles, headings and text as you \
         type; without it, this list is where a search lands. Each page is also a markdown \
         file beside it.</p>\n<div class=\"groups\">\n",
    );
    let mut group: Option<&str> = None;
    for t in twins {
        if group != Some(t.group.as_str()) {
            if group.is_some() {
                out.push_str("</ul></section>\n");
            }
            let id = format!("g-{}", slug(&t.group));
            let _ = writeln!(
                out,
                "<section aria-labelledby=\"{id}\"><h2 id=\"{id}\">{}</h2><ul>",
                esc(&t.group)
            );
            group = Some(t.group.as_str());
        }
        let _ = writeln!(out, "<li><a href=\"/{}\">{}</a></li>", t.path, esc(&t.title));
    }
    if group.is_some() {
        out.push_str("</ul></section>\n");
    }
    out.push_str("</div>\n");
    out
}

/// The inside of a page's `<main>`, without the menus and the pager, which only navigate.
fn main_of(html: &str) -> &str {
    let main = html.split_once("<main").map_or("", |m| m.1);
    let main = main.split_once('>').map_or("", |m| m.1);
    let main = main.split_once("</main>").map_or(main, |m| m.0);
    let main = main.split_once("</details></div>").map_or(main, |m| m.1);
    main.split_once("<nav class=\"pager\"").map_or(main, |m| m.0)
}

/// The `h2` headings of `main` as [id, text] pairs.
fn h2s(main: &str) -> Vec<[String; 2]> {
    main.split("<h2 id=\"")
        .skip(1)
        .filter_map(|h| {
            let (id, rest) = h.split_once('"')?;
            let inner = rest.split_once('>')?.1.split_once("</h2>")?.0;
            Some([id.to_owned(), text(inner)])
        })
        .collect()
}

/// `html` as plain text: tags dropped, the common entities decoded, white space collapsed.
fn text(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => {
                tag = false;
                out.push(' ');
            }
            c if !tag => out.push(c),
            _ => {}
        }
    }
    let out = out
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `s` escaped for HTML text.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_reads_as_its_headings_and_plain_text_without_its_navigation() {
        let html = "<main id=\"main\" tabindex=\"-1\"><div class=\"menus\"><details>\
                    <a href=\"#a\">Menu</a></details></div><h1>T</h1><p>One &amp; <b>two</b></p>\
                    <h2 id=\"a\">A <code>x</code></h2><nav class=\"pager\">Next</nav></main>";
        let main = main_of(html);
        assert_eq!(h2s(main), [["a".to_owned(), "A x".to_owned()]]);
        assert_eq!(text(main), "T One & two A x");
    }
}
