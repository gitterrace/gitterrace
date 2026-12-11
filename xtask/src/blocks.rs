//! Every generated block of a hand-written page, as one table: which block of which page comes
//! from which registry. Pages that are generated whole have their own modules.

#[cfg(test)]
mod tests;

use std::path::Path;

use anyhow::{Context as _, Result};
use gitterrace_actions::config::{MAX_TIMEOUT, WINDOWS_EXTENSIONS};
use gitterrace_actions::runner::{
    MAX_ARGV_BYTES, MAX_RUNNING, MAX_VALUE_BYTES, PER_MINUTE, WINDOWS_KILL_FORCE, WINDOWS_KILL_TREE,
};
use gitterrace_actions::schema::{
    ACTION_KEYS, ENV_VARS, Item, KINDS, MODIFIERS, PAYLOAD_FIELDS, PLACEHOLDERS, SCRIPT_KEYS,
    SEND_KEYS, SEND_PLACEHOLDERS,
};
use gitterrace_actions::{Config, SOURCE_FORMAT, examples};

use crate::action_scripts::Script;
use crate::facts::Workspace;
use crate::out::{Out, items, series, table, ticks};
use crate::readme_agents_md as readme;

const README: &str = "README.md";
/// The docs page the README's install and quickstart blocks are shared with.
const START: &str = "docs/getting-started.md";
const ACTIONS: &str = "docs/actions.md";
const ARCH: &str = "docs/architecture.md";
const BENCH: &str = "docs/benchmarks.md";

/// The widest a generated markdown table row may be, so the page stays readable and short.
pub const TABLE_ROW_MAX: usize = 100;

/// What a block is made from.
struct Ctx<'a> {
    root: &'a Path,
    ws: &'a Workspace,
    scripts: &'a [Script],
}

/// Writes one block.
type Write = fn(&Ctx<'_>) -> Result<String>;

/// Page, block id and the function that writes the block. A block the table leaves out is
/// reported by `check` as having no generator.
const BLOCKS: &[(&str, &str, Write)] = &[
    (README, "pitch", |c| Ok(readme::pitch(c.ws))),
    (README, "msrv", |c| Ok(readme::msrv(c.ws))),
    (README, "install", |c| Ok(readme::install_md(c.ws))),
    (README, "quickstart", |_| Ok(readme::quickstart_md())),
    (START, "msrv", |c| Ok(readme::msrv(c.ws))),
    (START, "install", |c| Ok(readme::install_md(c.ws))),
    (START, "quickstart", |_| Ok(readme::quickstart_md())),
    (START, "upgrade", |c| Ok(readme::upgrade_md(c.ws))),
    (START, "verify", |c| Ok(readme::verify_md(c.ws))),
    (START, "windows-paths", |_| Ok(readme::windows_paths_md())),
    (README, "commands", |_| Ok(readme::commands())),
    (README, "actions", |c| Ok(readme::actions(c.scripts))),
    (README, "source-line", |_| Ok(source_line())),
    (README, "send-defaults", |_| Ok(send_defaults())),
    (README, "license", |c| Ok(readme::license_md(c.ws))),
    (README, "demo", |c| Ok(readme::demo_md(c.ws))),
    (README, "shots", |_| Ok(readme::shots_md())),
    ("AGENTS.md", "crates", |c| Ok(readme::crate_table(c.ws))),
    (ACTIONS, "kinds", |_| Ok(kinds())),
    (ACTIONS, "payload", |_| Ok(payload())),
    (ACTIONS, "env", |_| Ok(format!("{}.\n", ticks(ENV_VARS.iter().map(|(k, _)| k)).join(", ")))),
    (ACTIONS, "action-keys", |_| Ok(action_keys())),
    (ACTIONS, "placeholders", |_| Ok(placeholders())),
    (ACTIONS, "starter", |_| Ok(starter())),
    (ACTIONS, "send", |_| Ok(send())),
    (ACTIONS, "scripts", |c| Ok(script_table(c.scripts))),
    (ACTIONS, "limits", |_| Ok(limits())),
    (ACTIONS, "source-line", |_| Ok(source_line())),
    (ACTIONS, "agents", |_| Ok(agents())),
    (ACTIONS, "windows", |_| Ok(windows())),
    (ACTIONS, "load-limits", |_| Ok(load_limits())),
    (ARCH, "crates", |c| readme::crate_diagram(c.ws)),
    (ARCH, "routes", |_| Ok(routes())),
    (ARCH, "languages", |_| Ok(languages())),
    (ARCH, "cache", |_| Ok(cache())),
    (ARCH, "user-files", |_| Ok(user_files())),
    (BENCH, "corpus", |c| bench_report(c.root, "--corpus")),
    (BENCH, "budgets", |c| bench_report(c.root, "--budgets")),
    (BENCH, "gates", |c| bench_report(c.root, "--gates")),
    (BENCH, "work", |c| work_counts(c.root)),
    (BENCH, "results", |c| bench_report(c.root, "--print")),
    ("docs/using.md", "keys", |_| Ok(keys())),
    ("docs/using.md", "log-filter", |_| Ok(log_filter())),
    ("docs/mcp.md", "risk-terms", |_| Ok(risk_terms())),
    ("docs/mcp.md", "prompt-args", |_| Ok(prompt_args())),
];

/// Every block of [`BLOCKS`], each example block of the actions registry, and the screenshot
/// gallery, which is a whole file.
pub fn render(root: &Path, ws: &Workspace, scripts: &[Script]) -> Result<Vec<Out>> {
    let cx = Ctx { root, ws, scripts };
    let mut outs = Vec::new();
    for (page, id, write) in BLOCKS {
        outs.push(Out::block(*page, *id, write(&cx)?));
    }
    for spec in &examples::SPECS {
        outs.push(Out::block(spec.doc, spec.block, examples::render(spec)?));
    }
    outs.push(Out::file("docs/screenshots/README.md", crate::credit::gallery_md()));
    Ok(outs)
}

const fn yes(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

fn kinds() -> String {
    let rows: Vec<String> = KINDS
        .iter()
        .map(|(k, doc)| format!("`{}` ({})", k.name(), doc.trim_end_matches('.').to_lowercase()))
        .collect();
    format!("{}.\n", rows.join(", "))
}

fn payload() -> String {
    table(
        &["Field", "Type", "Always there", "Description"],
        PAYLOAD_FIELDS
            .iter()
            .map(|f| format!("`{}` | {} | {} | {}", f.name, f.ty, yes(f.required), f.doc)),
    )
}

fn key_table(title: &str, intro: &str, keys: &[Item]) -> String {
    let rows = keys.iter().filter(|i| !repeats_script(i)).map(|i| {
        format!("`{}` | {} | {} | {} | {}", i.name, i.ty, yes(i.required), i.default, i.doc)
    });
    let head = ["Key", "Type", "Required", "Default", "Description"];
    format!("### {title}\n\n{intro}\n\n{}", table(&head, rows))
}

/// A key whose whole description only points back at the same key of a `[[script]]`.
fn repeats_script(i: &Item) -> bool {
    i.doc.starts_with("As in a script.") && i.doc.len() < 45
}

/// The key tables of `[[script]]` and `[[action]]`, with the action keys that only repeat a
/// script's said once under the table.
fn action_keys() -> String {
    let names = |over: bool| -> Vec<String> {
        let same = ACTION_KEYS.iter().filter(|i| repeats_script(i));
        ticks(same.filter(|i| i.doc.contains("Overrides") == over).map(|i| i.name))
    };
    let script = "A command line written once, for several actions.";
    let action = "One menu entry. It runs either its own `command` or a `script`.";
    format!(
        "{}\n{}\nAs in a script: {} (these override the script's) and {}.\n",
        key_table("`[[script]]`", script, &SCRIPT_KEYS),
        key_table("`[[action]]`", action, &ACTION_KEYS),
        series(&names(true), "and"),
        series(&names(false), "and"),
    )
}

fn placeholders() -> String {
    let rows = PLACEHOLDERS
        .iter()
        .map(|(name, repo, doc)| format!("`{{{name}}}` | {} | {doc}", yes(*repo)));
    let modifiers = MODIFIERS.iter().map(|(name, doc)| format!("`{{name:{name}}}` | {doc}"));
    format!(
        "{}\n{}",
        table(&["Placeholder", "From the repository", "Value"], rows),
        table(&["Modifier", "Effect"], modifiers)
    )
}

/// One block of the starter file, read as text so the generator needs no second schema.
struct Entry {
    table: &'static str,
    id: String,
    enabled: bool,
    about: String,
    vars: Vec<String>,
}

/// The blocks of `defaults/actions.toml`: a chunk is the comment lines right above a
/// `[[send]]` or `[[action]]` header, down to the next blank line.
fn starter_entries() -> Vec<Entry> {
    let value = |text: &str, key: &str| {
        text.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned())
        })
    };
    let vars = |v: String| -> Vec<String> {
        let pairs = v.trim_matches(['{', '}', ' ']).split(',').filter_map(|kv| kv.split_once('='));
        ticks(pairs.map(|(k, _)| k.trim()))
    };
    let header = |chunk: &str, t: &str| {
        let h = format!("[[{t}]]");
        chunk.starts_with(&h) || chunk.contains(&format!("\n{h}"))
    };
    Config::STARTER
        .split("\n\n")
        .filter_map(|chunk| {
            let table = ["send", "action"].into_iter().find(|t| header(chunk, t))?;
            let about: Vec<&str> = chunk.lines().filter_map(|l| l.strip_prefix("# ")).collect();
            let body: Vec<&str> = chunk.lines().filter(|l| !l.starts_with('#')).collect();
            let text = body.join("\n");
            Some(Entry {
                table,
                id: value(&text, "id")?,
                enabled: value(&text, "enabled").is_none_or(|e| e == "true"),
                about: about.join(" "),
                vars: value(&text, "vars").map(vars).unwrap_or_default(),
            })
        })
        .collect()
}

/// The first sentence of `about`, cut at a word to fit `budget` columns.
fn summary(about: &str, budget: usize) -> String {
    let first = about.split_once(". ").map_or(about, |(f, _)| f).trim_end_matches('.');
    if first.chars().count() <= budget {
        return first.to_owned();
    }
    let mut out = String::new();
    for w in first.split(' ') {
        if out.chars().count() + w.chars().count() + 4 > budget {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out.push_str("...");
    out
}

fn starter() -> String {
    let entries = starter_entries();
    let part = |kind: &str, title: &str| {
        let rows = entries.iter().filter(|e| e.table == kind).map(|e| {
            let (head, tail) = (format!("`{}` | ", e.id), format!(" | {}", e.vars.join(", ")));
            // The row's own `| ` and ` |` count too.
            let budget = TABLE_ROW_MAX.saturating_sub(head.len() + tail.len() + 4);
            format!("{head}{}{tail}", summary(&e.about, budget))
        });
        format!("{title}:\n\n{}", table(&["Entry", "What it does", "`vars`"], rows))
    };
    let on = ticks(entries.iter().filter(|e| e.enabled).map(|e| &e.id));
    // Linked, not copied: `git terrace init` writes the real file, a copy doubled the page.
    format!(
        "{}\n{}\nOn in the starter file: {}. The rest are off.\n\n\
         A cell ending in `...` is cut short. The whole text of every entry is in the file \
         `git terrace init` writes: \
         [defaults/actions.toml](../crates/gitterrace-actions/defaults/actions.toml).\n",
        part("send", "Send to targets"),
        part("action", "Actions"),
        on.join(", ")
    )
}

fn send() -> String {
    let rows = SEND_PLACEHOLDERS.iter().map(|(name, doc)| format!("`{{{name}}}` | {doc}"));
    format!(
        "\n{}\n{}\n\n{}",
        table(&["Placeholder", "Value"], rows),
        gitterrace_actions::send::scheme_rule(),
        key_table("`[[send]]`", "One Send to target: a `url` template.", &SEND_KEYS)
    )
}

/// The whole Security list of the actions page: the file and field rules, then the fixed run
/// limits from the runner and loader constants. One generated list, so the page never shows
/// a hand list and a generated one as two lists.
fn limits() -> String {
    let output = gitterrace_config::keys()
        .iter()
        .find(|k| k.id == "limits.action_output_kb")
        .map_or_else(String::new, |k| k.default.clone());
    items([
        "The file must be a regular file outside every served repository. On Unix it and its \
         folder must also be owned by you and not writable by group or others. Windows checks \
         neither and relies on the profile folder's ACLs, as the \
         [security model](security.md#accepted-risks) explains. Actions are \
         off on a public server, on a non-loopback bind and with `--no-actions`, and never \
         offered to MCP."
            .to_owned(),
        "Every field is untrusted repository text. In a script, quote it and never `eval` it."
            .to_owned(),
        format!(
            "No shell between gitterrace and the program: a placeholder is one argument, never \
             parsed. Scrubbed environment, timeout, at most {MAX_RUNNING} runs at once, \
             {PER_MINUTE} a minute."
        ),
        format!(
            "A `timeout` is at most {} s. That ceiling is fixed and no setting raises it. Each \
             stream of output keeps its first `limits.action_output_kb` (default {output} KiB) \
             and drops the rest.",
            MAX_TIMEOUT.as_secs()
        ),
    ])
}

fn script_table(scripts: &[Script]) -> String {
    let rows = scripts
        .iter()
        .map(|sc| format!("[`{f}`](actions/{f}) | {} | {}", sc.summary, sc.needs, f = sc.file));
    table(&["Script", "Does", "Needs"], rows)
}

/// The machine line every note ends with.
fn source_line() -> String {
    format!("```text\n{SOURCE_FORMAT}\n```\n")
}

/// The starter's coding agents as one sentence: the entry id and the menu text it shows.
fn agents() -> String {
    let rows: Vec<String> =
        examples::agents().iter().map(|(id, label)| format!("`{id}` (**{label}**)")).collect();
    format!("The entries are {}.\n", rows.join(", "))
}

/// What only Windows does, from the constants the code runs on.
fn windows() -> String {
    let dir = gitterrace_config::WINDOWS_CONFIG_ENV;
    let exts = ticks(WINDOWS_EXTENSIONS.iter().map(|e| format!(".{e}")));
    items([
        format!(
            "`actions.toml` is read from `%{dir}%\\gitterrace`, with no owner or mode check. \
             Background processes a script starts are not reaped when the action completes \
             normally."
        ),
        format!("`command[0]` must be an {}.", series(&exts, "or")),
        format!(
            "A timeout ends the process tree with `taskkill {WINDOWS_KILL_TREE}`, then \
             `taskkill {WINDOWS_KILL_FORCE}`."
        ),
    ])
}

/// The size bounds checked when a run starts, from the runner constants.
fn load_limits() -> String {
    format!(
        "A value with a zero byte (NUL), a value over {} KiB, or arguments over {} KiB together \
         refuse the run with a toast. Nothing is cut short. Send large text on stdin.",
        MAX_VALUE_BYTES / 1024,
        MAX_ARGV_BYTES / 1024
    )
}

fn routes() -> String {
    let pages = gitterrace_web::sitemap::PAGES.iter();
    table(&["Route", "Shows"], pages.map(|p| format!("{} | {}", p.shown, p.does)))
}

/// The highlighted languages as one comma-separated paragraph, from the syntax set the binary
/// ships, so the list cannot drift from what the code view does.
fn languages() -> String {
    let names = gitterrace_web::highlighted_languages();
    format!("{} languages: {}.\n", names.len(), names.join(", "))
}

/// The files that hold the user's own data, from the list every cache reset spares.
fn user_files() -> String {
    let list = series(&ticks(gitterrace_index::USER_FILES), "and");
    format!("{list} hold user state, so a wipe or an older build spares them.\n")
}

fn cache() -> String {
    let rows = gitterrace_index::CACHE_FILES.iter().map(|(name, doc)| format!("`{name}` | {doc}"));
    let v = gitterrace_index::FORMAT_VERSION;
    format!("{}\nThe format version is `{v}`, stored as `v{v}`.\n", table(&["File", "Holds"], rows))
}

/// The stored counted-work baseline as a table: the numbers `make work-check` holds the gate to.
/// They are counts, so the same on every machine and run, and the page cannot go stale: a changed
/// baseline changes this block and `make docs-check` fails until `make docs-gen` ran.
fn work_counts(root: &Path) -> Result<String> {
    let path = root.join("schwarzwald/config/work-baseline.json");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let json: serde_json::Value = serde_json::from_str(&text).context("work-baseline.json")?;
    let cases = json.as_object().context("work-baseline.json is not an object")?;
    let rows = cases
        .iter()
        .map(|(name, counts)| {
            let n = |key: &str| {
                let value = counts.get(key).and_then(serde_json::Value::as_u64);
                value.with_context(|| format!("{name}: {key}"))
            };
            Ok(format!(
                "{name} | {} | {} | {} | {}",
                n("objects_read")?,
                n("pages_rendered")?,
                n("bytes_scanned")?,
                n("link_scan_steps")?
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let head = ["Case", "Objects read", "Pages rendered", "Bytes scanned", "Link-scan steps"];
    Ok(table(&head, rows))
}

/// A benchmark block from `scripts/bench/bench-report.py`: `--corpus` lists the repos with their
/// source links from `tests/bench/corpus.toml`, `--print` renders the newest result file.
fn bench_report(root: &Path, flag: &str) -> Result<String> {
    let out = std::process::Command::new("python3")
        .args(["scripts/bench/bench-report.py", flag])
        .current_dir(root)
        .output()
        .context("running scripts/bench/bench-report.py")?;
    let err = String::from_utf8_lossy(&out.stderr);
    anyhow::ensure!(out.status.success(), "bench-report.py: {err}");
    String::from_utf8(out.stdout).context("bench-report.py output")
}

/// The commit filter's keywords, from the table the parser and the field's completions read.
fn log_filter() -> String {
    let rows = gitterrace_index::query::KEYWORDS
        .iter()
        .map(|k| format!("`{}` | {}", k.syntax.replace('|', "\\|"), k.description));
    format!(
        "{}\nA period is `1w`, `1m`, `3m` or `1y`, counted back from the newest commit.\n",
        table(&["Syntax", "Matches"], rows)
    )
}

/// The terms of a review plan's risk with their points, from the weights the plan scores with.
fn risk_terms() -> String {
    let rows = gitterrace_api::risk_terms().into_iter().map(|(n, rule)| format!("`{n}` | {rule}"));
    table(&["Term", "Points"], rows)
}

/// The `review_change` prompt's arguments, from the live prompt registry.
fn prompt_args() -> String {
    let docs = gitterrace_api::McpServer::prompt_docs();
    let review = docs.iter().filter(|p| p.name == "review_change").flat_map(|p| &p.params);
    table(&["Argument", "Meaning"], review.map(|a| format!("`{}` | {}", a.name, a.description)))
}

/// The Keys table, from the list the `?` sheet in `nav.js` renders. Only the keys with a guide
/// wording appear: the sheet has the rest.
fn keys() -> String {
    let all = gitterrace_web::shortcuts();
    let rows =
        all.iter().filter_map(|k| Some(format!("{} | {}", key_cell(&k.keys), k.doc.as_ref()?)));
    table(&["Key", "Does"], rows)
}

/// `g c` as "`g` then `c`", `j / k` as "`j`, `k`", one key as itself.
fn key_cell(keys: &str) -> String {
    if keys.contains(" / ") {
        return ticks(keys.split(" / ")).join(", ");
    }
    ticks(keys.split(' ')).join(" then ")
}

/// What the starter turns on by itself, as one sentence for the front page.
fn send_defaults() -> String {
    let defaults = examples::enabled_by_default();
    let on: Vec<String> = defaults.iter().map(|(_, label)| format!("**{label}**")).collect();
    format!("Out of the box only {} works.\n", on.join(" and "))
}
