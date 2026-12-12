fn render(src: &str) -> String {
    let base = Base::new("HEAD", "");
    render_with(src, base)
}

use crate::markdown::{Base, render_with, resolve_path, slugify};

fn at(src: &str, dir: &str) -> String {
    render_with(src, Base::new("abc123", dir))
}

#[test]
fn renders_and_neutralizes_html() {
    let out = render("# Hi\n\n<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n");
    assert!(out.contains("Hi</h2>"));
    assert!(!out.contains("<script"));
    assert!(!out.contains("onerror"));
    assert!(!out.contains("alert"));
}

#[test]
fn only_checkbox_inputs_survive() {
    let out = render("<input type=\"password\" name=\"p\">\n\n- [x] done\n");
    assert!(!out.contains("password"), "{out}");
    assert!(out.contains("type=\"checkbox\""), "{out}");
}

#[test]
fn javascript_urls_are_dropped() {
    let out = render("[x](javascript:alert(1))\n");
    assert!(!out.contains("javascript"));
}

#[test]
fn drops_comments_after_front_matter() {
    let out = render("---\ntitle: x\n---\n\n<!-- note -->\n\n# Real\n");
    assert!(!out.contains("note"));
    assert!(out.contains("Real</h2>"));
    assert!(!out.contains("<h3"));
}

#[test]
fn front_matter_becomes_a_table() {
    let out = render(
        "---\ntitle: Design contract\ndescription: \"The grammar: twelve rules\"\nname: \
        'q'\ntags:\n  - a\n  - b\n---\n# Doc\n",
    );
    for want in [
        "<table class=\"fm\"><caption class=\"vh\">Front matter</caption>",
        "<th scope=\"row\">title</th><td>Design contract</td>",
        "<td>The grammar: twelve rules</td>",
        "<td>q</td>",
        "<td>a, b</td>",
        "Doc</h2>",
    ] {
        assert!(out.contains(want), "{want} in {out}");
    }
}

#[test]
fn front_matter_values_are_escaped_text() {
    let out = render("---\ntitle: <script>alert(1)</script> [x](http://e.com)\n---\nbody\n");
    assert!(!out.contains("<script"), "{out}");
    assert!(out.contains("&lt;script&gt;"), "{out}");
    assert!(!out.contains("<a "), "{out}");
}

#[test]
fn nested_front_matter_falls_back_to_code() {
    let out = render("---\nauthor:\n  name: x\n  mail: y\n---\nbody\n");
    assert!(!out.contains("class=\"fm\""), "{out}");
    assert!(out.contains("<pre><code>"), "{out}");
    assert!(out.contains("  name: x"), "{out}");
}

#[test]
fn no_or_unterminated_front_matter_is_plain_markdown() {
    let out = render("# T\n\ntext\n");
    assert!(!out.contains("fm"), "{out}");
    let out = render("---\ntitle: x\n\ntext\n");
    assert!(!out.contains("class=\"fm\""), "{out}");
    assert!(out.contains("<hr"), "{out}");
}

#[test]
fn front_matter_handles_crlf() {
    let out = render("---\r\ntitle: Hi\r\n---\r\n# Doc\r\n");
    let row = "<th scope=\"row\">title</th><td>Hi</td>";
    assert!(out.contains(row) && out.contains("Doc</h2>"), "{out}");
}

#[test]
fn allows_safe_html() {
    let out = render(
        "<details><summary>More</summary>\n\nbody <kbd>Ctrl</kbd> \
        H<sub>2</sub>O<br>\n\n</details>\n",
    );
    assert!(out.contains("<details>"));
    assert!(out.contains("<summary>More</summary>"));
    assert!(out.contains("<kbd>Ctrl</kbd>"));
    assert!(out.contains("<sub>2</sub>"));
}

#[test]
fn hostile_class_and_id_are_neutralised() {
    let out = render(
        "<div class=\"ov-back\" id=\"L1\">x</div>\n\n<p class=\"language-rs ov-back\">y</p>\n",
    );
    assert!(!out.contains("ov-back"), "{out}");
    assert!(!out.contains("id=\"L1\""), "{out}");
    assert!(out.contains("id=\"user-content-L1\""), "{out}");
    assert!(out.contains("class=\"language-rs\""), "{out}");
}

#[test]
fn heading_anchors_use_the_common_slug_rule() {
    assert_eq!(slugify("Hello, World! v1.2_x"), "hello-world-v12_x");
    let out = render("## Same\n\n## Same\n\n## `Code` & more\n");
    assert!(out.contains("id=\"same\""));
    assert!(out.contains("id=\"same-1\""));
    assert!(out.contains("id=\"code--more\""));
    assert!(out.contains("class=\"anchor\" href=\"#same\""));
}

#[test]
fn relative_links_resolve_against_directory() {
    assert_eq!(resolve_path("docs/guide", "../a.md"), "docs/a.md");
    assert_eq!(resolve_path("docs", "/top.md"), "top.md");
    assert_eq!(resolve_path("", "../../x"), "x");
    let out = at("[a](../a.md#frag) [d](sub/) [x](https://e.com/a) [h](#intro)", "docs/guide");
    assert!(out.contains("href=\"/blob/abc123/docs/a.md#frag\""));
    assert!(out.contains("href=\"/tree/abc123/docs/guide/sub\""));
    assert!(out.contains("href=\"https://e.com/a\""));
    assert!(out.contains("href=\"#intro\""));
}

#[test]
fn picture_keeps_its_colour_scheme_sources() {
    let out = at(
        "<picture>\n<source media=\"(prefers-color-scheme: dark)\" srcset=\"b/d.svg\">\n<img \
        alt=\"x\" src=\"b/l.svg\">\n</picture>",
        "docs",
    );
    assert!(out.contains("<picture>"), "{out}");
    assert!(out.contains("media=\"(prefers-color-scheme: dark)\""), "{out}");
    assert!(out.contains("srcset=\"/raw/abc123/docs/b/d.svg\""), "{out}");
    assert!(out.contains("src=\"/raw/abc123/docs/b/l.svg\""), "{out}");
    // Other queries and candidate lists are not passed through.
    let odd = at(
        "<picture><source media=\"print\" srcset=\"a.svg 1x, b.svg 2x\"><img \
        src=\"l.svg\"></picture>",
        "",
    );
    assert!(!odd.contains("media=") && !odd.contains("srcset="), "{odd}");
}

#[test]
fn alerts_render_with_kind_classes() {
    let out = render("> [!WARNING]\n> careful\n");
    assert!(out.contains("markdown-alert markdown-alert-warning"));
    assert!(out.contains("markdown-alert-title\">Warning"));
    assert!(out.contains("careful"));
    assert!(!out.contains("[!WARNING]"));
}

#[test]
fn gfm_tables_tasks_strike_footnotes_autolinks() {
    let out = render(
        "|a|b|\n|:-|-:|\n|1|2|\n\n- [x] done\n- [ ] todo\n\n~~gone~~\n\nnote[^1]\n\n[^1]: the \
        note\n\nhttps://example.com\n",
    );
    assert!(out.contains("<table data-line=\"1-3\">"), "{out}");
    assert!(out.contains("align=\"left\"") && !out.contains("style="), "{out}");
    assert!(out.contains("type=\"checkbox\""));
    assert!(out.contains("<del>gone</del>"));
    assert!(out.contains("footnote-reference"));
    assert!(out.contains("the note"));
}

#[test]
fn mermaid_fence_becomes_pre() {
    let r = render_with(
        "```mermaid\ngraph TD; A-->B\n```\n",
        Base {
            rev: "r".into(),
            dir: String::new(),
            highlight_bytes: crate::highlight::HIGHLIGHT_BYTES,
        },
    );
    assert!(
        r.contains("<pre class=\"mermaid\" data-line=\"1-3\">graph TD; A--&gt;B\n</pre>"),
        "{r}"
    );
}

#[test]
fn code_fences_are_highlighted_with_classes() {
    let out = render("```rust\nfn main() {}\n```\n\n```nope\n<b>\n```\n");
    assert!(out.contains("class=\"language-rust\""));
    assert!(out.contains("class=\"s-"));
    assert!(!out.contains("style="));
    assert!(out.contains("&lt;b&gt;"));
}

#[test]
fn outline_lists_headings_in_order_with_ids_and_levels() {
    let doc = crate::markdown::render_doc(
        "# Title\n\n## Install\n\n### From source\n\n## Usage\n\n## Usage\n",
        Base::new("HEAD", ""),
    );
    let rail = crate::markdown::outline_rail(&doc.outline);
    let at = |needle: &str| rail.find(needle).unwrap_or_else(|| panic!("{needle} in {rail}"));
    assert!(at("#install") < at("#from-source"));
    assert!(at("#from-source") < at("#usage\""));
    assert!(rail.contains("<li class=\"d1\"><a href=\"#from-source\""));
    assert!(rail.contains("<li class=\"d0\"><a href=\"#install\""));
    assert!(rail.contains("#usage-1"));
    assert!(!rail.contains("Title"), "a lone h1 is not listed");
    assert!(doc.html.contains("id=\"usage-1\""));
}

#[test]
fn outline_is_hidden_below_three_headings() {
    let doc = crate::markdown::render_doc("## A\n\n## B\n\n#### C\n", Base::new("HEAD", ""));
    assert_eq!(crate::markdown::outline_rail(&doc.outline).len(), 0);
    assert_eq!(crate::markdown::outline_menu(&doc.outline, false).len(), 0);
}

#[test]
fn outline_lists_h1_only_when_several_and_escapes_text() {
    let doc = crate::markdown::render_doc(
        "# One\n\n# Two & <i>x</i>\n\n## Three\n",
        Base::new("HEAD", ""),
    );
    let menu = crate::markdown::outline_menu(&doc.outline, false);
    assert!(menu.contains(">One</a>") && menu.contains(">Two &amp; x</a>"));
    assert!(!menu.contains("<i>"));
}
