//! Guards on the generated blocks and on the hand-written pages around them.

use std::collections::BTreeSet;
use std::path::Path;

use gitterrace_api::McpServer;

use crate::blocks::{TABLE_ROW_MAX, render};
use crate::facts;
use crate::out::Out;

/// Blocks whose rows are still wider than `TABLE_ROW_MAX`, with their widest row today. A
/// ratchet that only falls: a block may not get wider, and when it gets narrower the cap must
/// be lowered to match (or the entry dropped once it fits). Any block not listed must fit.
const STILL_WIDE: &[(&str, usize)] = &[
    ("send", 283),
    ("placeholders", 266),
    ("action-keys", 263),
    ("payload", 154),
    ("scripts", 322),
    ("cache", 165),
    ("routes", 263),
];

/// No generated markdown table row is wider than `TABLE_ROW_MAX`, in any block. A long cell
/// grows the page past its line cap once the rows wrap.
#[test]
fn generated_table_rows_stay_narrow() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let ws = facts::load(&root).expect("workspace facts");
    let scripts = crate::action_scripts::load(&root).expect("action scripts");
    let mut bad = Vec::new();
    for out in render(&root, &ws, &scripts).expect("render") {
        // The cap holds the docs pages; the README and AGENTS.md blocks are not held to it.
        let Out::Block { path, id, body } = out else {
            continue;
        };
        if !path.starts_with("docs/") {
            continue;
        }
        let widest = body
            .lines()
            .filter(|l| l.starts_with('|'))
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0);
        let cap =
            STILL_WIDE.iter().find(|(name, _)| *name == id).map_or(TABLE_ROW_MAX, |(_, cap)| *cap);
        if widest > cap {
            let row = body.lines().find(|l| l.chars().count() == widest).unwrap_or("");
            bad.push(format!(
                "{path} [{id}]: widest row is {widest} columns, cap {cap}: {}",
                row.chars().take(40).collect::<String>()
            ));
        } else if cap > TABLE_ROW_MAX && widest < cap {
            bad.push(format!(
                "{path} [{id}]: widest row shrank to {widest}, lower its STILL_WIDE cap from \
                 {cap} (drop the entry if it fits {TABLE_ROW_MAX})"
            ));
        }
    }
    assert!(bad.is_empty(), "generated table rows too wide:\n{}", bad.join("\n"));
}

/// Every test the security pages name in backticks exists as a `fn` in the workspace, so a
/// renamed or deleted test cannot leave a door "held" by nothing.
#[test]
fn every_test_the_security_pages_name_exists() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut source = String::new();
    let mut stack = vec![root.join("crates")];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).expect("read dir").flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                source.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
            }
        }
    }
    let mut bad = Vec::new();
    for page in ["docs/security.md", "docs/architecture.md"] {
        let text = std::fs::read_to_string(root.join(page)).expect("page");
        for word in text.split('`').skip(1).step_by(2) {
            let is_test =
                word.len() > 24 && word.chars().all(|c| c.is_ascii_lowercase() || c == '_');
            if is_test && !source.contains(&format!("fn {word}(")) {
                bad.push(format!("{page}: {word}"));
            }
        }
    }
    assert!(bad.is_empty(), "tests named in the docs do not exist: {bad:?}");
}

/// Every `make <target>` the contributor and benchmark pages name is a target of the
/// Makefile, so a renamed target fails here instead of leaving a command that does nothing.
#[test]
fn every_make_target_the_docs_name_exists() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let makefile = std::fs::read_to_string(root.join("Makefile")).expect("Makefile");
    let targets: BTreeSet<&str> = makefile
        .lines()
        .filter(|l| !l.starts_with(['\t', ' ', '#', '.']))
        .filter_map(|l| l.split_once(':'))
        .flat_map(|(names, _)| names.split_whitespace())
        .collect();
    let mut bad = Vec::new();
    for page in ["CONTRIBUTING.md", "docs/benchmarks.md"] {
        let text = std::fs::read_to_string(root.join(page)).expect("page");
        for span in text.split('`').skip(1).step_by(2) {
            let Some(rest) = span.strip_prefix("make ") else { continue };
            let name = rest.split_whitespace().next().unwrap_or_default();
            if !name.contains('=') && !targets.contains(name) {
                bad.push(format!("{page}: make {name}"));
            }
        }
    }
    assert!(bad.is_empty(), "docs name make targets the Makefile lacks: {bad:?}");
}

/// The source of the shared API types, where a response field is declared.
/// Every string an `enum` or `const` of the generated `docs/openapi.json` allows.
fn openapi_values(root: &Path) -> Vec<String> {
    fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, x) in m {
                    match (k.as_str(), x) {
                        ("enum", serde_json::Value::Array(a)) => {
                            out.extend(a.iter().filter_map(|s| s.as_str().map(str::to_owned)));
                        }
                        ("const", serde_json::Value::String(s)) => out.push(s.clone()),
                        _ => walk(x, out),
                    }
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let text = std::fs::read_to_string(root.join("docs/openapi.json")).expect("openapi");
    let doc: serde_json::Value = serde_json::from_str(&text).expect("openapi json");
    let mut out = Vec::new();
    walk(&doc, &mut out);
    out
}

fn types_source(root: &Path) -> String {
    let mut all = String::new();
    let mut dirs = vec![root.join("crates/gitterrace-types/src")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).expect("types dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if let Ok(text) = std::fs::read_to_string(&path) {
                all.push_str(&text);
            }
        }
    }
    all
}

/// Every `snake_case` word in backticks on the agent page is a tool, a prompt, one of their
/// arguments or a response field of the shared types, so a renamed tool fails here instead of
/// misleading an agent.
#[test]
fn every_name_in_the_agent_page_is_in_the_mcp_registry() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let page = std::fs::read_to_string(root.join("docs/mcp.md")).expect("docs/mcp.md");
    let mut known: BTreeSet<String> = BTreeSet::new();
    for d in McpServer::tool_docs().into_iter().chain(McpServer::prompt_docs()) {
        known.insert(d.name.clone());
        known.extend(d.params.iter().map(|p| p.name.clone().into_owned()));
    }
    let fields = types_source(&root);
    // An answer's enum values, as the OpenAPI document generated from the types spells them.
    known.extend(openapi_values(&root));
    known.extend(gitterrace_api::insight_list().map(|(name, _)| (*name).to_owned()));
    let mut bad = Vec::new();
    for word in page.split('`').skip(1).step_by(2) {
        let snake = word.contains('_') && word.chars().all(|c| c.is_ascii_lowercase() || c == '_');
        if snake && !known.contains(word) && !fields.contains(&format!("pub {word}:")) {
            bad.push(word.to_owned());
        }
    }
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "docs/mcp.md names things the MCP registry lacks: {bad:?}");
}
