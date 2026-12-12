use askama::Template;

use super::{FILTER_DOCS, LogFilter, filter_help, squeeze_blank_lines};

#[test]
fn runs_of_blank_lines_in_a_message_body_become_one() {
    assert_eq!(squeeze_blank_lines("a\n\n\n\n\nb\n\nc"), "a\n\nb\n\nc");
    assert_eq!(squeeze_blank_lines("a\n   \n\t\nb"), "a\n\nb");
    assert_eq!(squeeze_blank_lines("one\ntwo"), "one\ntwo");
}

fn escaped(s: &str) -> String {
    s.replace('&', "&#38;").replace('<', "&#60;").replace('>', "&#62;").replace('"', "&#34;")
}

#[test]
fn filter_help_lists_every_keyword() {
    let html = LogFilter {
        action: "/log/HEAD".into(),
        text: String::new(),
        error: String::new(),
        keywords: Vec::new(),
        help: filter_help(),
        docs: FILTER_DOCS,
        related: Vec::new(),
    }
    .render()
    .expect("render");
    for k in gitterrace_index::query::KEYWORDS {
        let line = format!("<code>{}</code>", escaped(k.syntax));
        assert!(html.contains(&line), "no help line for {}: {html}", k.keyword);
    }
    assert!(html.contains("aria-label=\"Filter help\""));
    assert!(html.contains(FILTER_DOCS));
}
