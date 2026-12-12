//! A script added from JS runs the moment it arrives, which on a cached reload can be before
//! the deferred scripts (nav.js sets window.gtNav) have run. Every lazy script of ours throws
//! then and its page never wires up. Only gtLazy may add one, and only once the document is
//! parsed, so every deferred script has run.

use std::fs;
use std::path::Path;

/// Ways a file adds a script, matched after quotes are unified and whitespace is dropped:
/// createElement, createElementNS, and markup (innerHTML, insertAdjacentHTML, document.write).
const ADDS_SCRIPT: [&str; 3] = ["createElement(\"script\")", ",\"script\")", "<script"];

fn adds_script(src: &str) -> bool {
    let flat: String = src
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '\'' || c == '`' { '"' } else { c })
        .collect();
    ADDS_SCRIPT.iter().any(|m| flat.contains(m))
}

/// Static files that add a script element, by name.
fn adders(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir)?.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "js")
            && fs::read_to_string(&p).is_ok_and(|s| adds_script(&s))
        {
            out.push(e.file_name().to_string_lossy().into_owned());
        }
    }
    out.sort();
    Ok(out)
}

#[test]
fn only_the_lazy_loader_and_the_vendored_diagram_add_scripts() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("static");
    assert_eq!(
        adders(&dir).expect("static dir"),
        ["app.js", "markdown.js"],
        "a new script injector must wait for DOMContentLoaded like gtLazy, then be named here"
    );
}

#[test]
fn the_lazy_loader_adds_its_script_only_once_the_document_is_parsed() {
    let app = include_str!("../../static/app.js");
    let at = app.find("var t = document.createElement(\"script\")").expect("loader");
    let tail = &app[at..];
    let end = tail.find("if (!done) return;").expect("loader end");
    let body = &tail[..end];
    assert!(body.contains("if (parsed) document.head.appendChild(t)"), "{body}");
    assert!(body.contains("addEventListener(\"DOMContentLoaded\""), "{body}");
    assert_eq!(body.matches("appendChild(t)").count(), 2, "an ungated append of the script");
}
