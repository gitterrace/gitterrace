//! The bar on top of every site page, from `templates/bar.html`, in the kit's frame: the brand
//! home, Docs with the docs list under it, the demo when there is one, the overflow menu that
//! folds them on a narrow screen, search and the source link as its icon alone.

use askama::Template;

/// The source host's mark (16x16 path), the source link in the bar.
const GH_MARK: &str = "M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38\n\
0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01\n\
-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64\n\
-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0\n\
1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87\n\
3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016\n\
8c0-4.42-3.58-8-8-8z";

#[derive(Template)]
#[template(path = "bar.html")]
struct Bar<'a> {
    name: &'a str,
    repo: &'a str,
    demo: &'a str,
    gh_mark: &'a str,
    docs_list: &'a str,
    current: bool,
}

/// The bar for the site `name` with its source at `repo`. `demo` is the live demo's URL, empty
/// when there is none, and then the bar has no Demo link. `docs_list` is the docs list under the
/// Docs link and in the overflow menu.
/// `current` marks the Docs link as the current page's section, on every page under /docs/.
pub(crate) fn bar(name: &str, repo: &str, demo: &str, docs_list: &str, current: bool) -> String {
    let mut out =
        Bar { name, repo, demo, gh_mark: GH_MARK, docs_list, current }.render().unwrap_or_default();
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::bar;

    /// The bar's links after the Docs list: the demo, the overflow menu, search and the source.
    fn top(b: &str) -> &str {
        b.split_once("</div>").map_or("", |x| x.1)
    }

    #[test]
    fn the_demo_link_is_there_only_with_a_demo() {
        let none = bar("r", "https://github.com/o/r", "", "", false);
        assert!(!none.contains("Demo"), "{none}");
        let one = bar("r", "https://github.com/o/r", "https://demo.example", "", false);
        let t = top(&one);
        // The demo is a plain link after the Docs list, and folds into the overflow menu too.
        assert!(t.contains(">Demo</a>"), "{one}");
        assert!(t.find(">Demo</a>") < t.find("<details"), "{one}");
        assert_eq!(one.matches("href=\"https://demo.example\"").count(), 2, "{one}");
        for b in [none, one] {
            assert_eq!(b.matches("<header class=\"top\">").count(), 1);
            let brand = "<a class=\"brand\" href=\"/\">r</a>\n<div class=\"navmenu\">";
            assert!(b.contains(brand), "{b}");
            assert!(b.contains("<details class=\"menu more\">") && !b.contains("docsmenu"), "{b}");
            assert!(b.contains("<form action=\"/search/\" role=\"search\">"), "{b}");
            assert!(b.contains("aria-label=\"r on GitHub\"") && !b.contains("<button"), "{b}");
        }
    }

    #[test]
    fn the_docs_link_is_current_only_under_the_docs() {
        let off = bar("r", "https://github.com/o/r", "", "", false);
        let on = bar("r", "https://github.com/o/r", "", "", true);
        assert!(!off.contains("aria-current"), "{off}");
        assert!(on.contains("<a href=\"/docs/\" aria-current=\"page\">Docs</a>"), "{on}");
    }

    #[test]
    fn the_name_and_urls_are_escaped() {
        let b = bar("a<b", "https://x/\"y", "", "", false);
        assert!(!b.contains("a<b") && !b.contains("x/\"y"), "{b}");
    }
}
