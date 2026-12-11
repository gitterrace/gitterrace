//! `docs/cli.md`, rendered from the clap definition the binary parses with: every command, its
//! usage and each argument with its value, help, default and values.

use std::fmt::Write as _;

use clap::{Arg, Command, CommandFactory as _};

use crate::out::{Out, items, table, ticks};
use crate::readme_agents_md::cli;

const PATH: &str = "docs/cli.md";

const INTRO: &str = "\
Everything the `git terrace` command line accepts, read from the same definition the binary
parses with. `git terrace --help` and `git terrace <command> --help` print the same text.
The global flags work on every command.
";

pub fn render() -> Out {
    let mut root = cli::Cli::command().bin_name("git terrace");
    root.build();
    let subs: Vec<&Command> = root.get_subcommands().filter(|c| c.get_name() != "help").collect();
    let named = |c: &Command| format!("git terrace {}", c.get_name());
    let rows = std::iter::once(("git terrace".to_owned(), &root))
        .chain(subs.iter().map(|c| (named(c), *c)))
        .map(|(name, c)| {
            let about = cell(&c.get_about().map(ToString::to_string).unwrap_or_default());
            format!("[`{name}`](#{}) | {}", name.replace(' ', "-"), with_dot(&about))
        });
    let mut s = format!("{INTRO}\n{}\n## `git terrace`\n\n", table(&["Command", "Does"], rows));
    s.push_str(&command_body(&root));
    let globals: Vec<&Arg> = visible(&root).filter(|a| a.is_global_set()).collect();
    let _ = write!(s, "\n## Global flags\n{}", grouped(&globals));
    for sub in subs {
        let _ = write!(s, "\n## `{}`\n\n{}", named(sub), command_body(sub));
    }
    Out::block(PATH, "cli", s)
}

/// `text` ending in a period: clap drops the period of a one-line about.
fn with_dot(text: &str) -> String {
    if text.ends_with('.') { text.to_owned() } else { format!("{text}.") }
}

fn visible(c: &Command) -> impl Iterator<Item = &Arg> {
    c.get_arguments()
        .filter(|a| !a.is_hide_set() && !matches!(a.get_id().as_str(), "help" | "version"))
}

fn command_body(c: &Command) -> String {
    let mut s = String::new();
    if let Some(about) = c.get_long_about().or_else(|| c.get_about()) {
        let about = about.to_string();
        let (first, rest) = about.split_once('\n').unwrap_or((&about, ""));
        let rest = if rest.is_empty() { String::new() } else { format!("\n{rest}") };
        let _ = write!(s, "{}{rest}\n\n", with_dot(first));
    }
    let usage = c.clone().render_usage().to_string();
    let _ = write!(s, "```sh\n{}\n```\n", usage.trim_start_matches("Usage: ").trim());
    let own: Vec<&Arg> = visible(c).filter(|a| !a.is_global_set()).collect();
    if !own.is_empty() {
        s.push_str(&grouped(&own));
    }
    s
}

/// The arguments under their `help_heading`, the ungrouped ones first and unlabelled.
fn grouped(args: &[&Arg]) -> String {
    let mut groups: Vec<(Option<&str>, Vec<&Arg>)> = Vec::new();
    for a in args {
        let h = a.get_help_heading();
        match groups.iter_mut().find(|g| g.0 == h) {
            Some(g) => g.1.push(a),
            None => groups.push((h, vec![a])),
        }
    }
    groups.sort_by_key(|g| g.0.is_some());
    let named = groups.iter().any(|g| g.0.is_some());
    let mut s = String::new();
    for (h, list) in &groups {
        s.push('\n');
        if let (true, Some(h)) = (named, h) {
            let _ = write!(s, "**{h}**\n\n");
        }
        s.push_str(&items(list.iter().map(|a| arg_item(a))));
    }
    s
}

/// One list item per argument: the name with its value as code, then the help, then the
/// default and the accepted values only when there are any. A list reads at any width, where a
/// table with mostly empty columns squeezes the help.
fn arg_item(a: &Arg) -> String {
    let mut line = name(a);
    let help =
        a.get_long_help().or_else(|| a.get_help()).map_or_else(String::new, ToString::to_string);
    let help = cell(&help);
    if !help.is_empty() {
        let _ = write!(line, ": {}.", help.trim_end_matches('.'));
    }
    let default: Vec<String> = a
        .get_default_values()
        .iter()
        .map(|v| v.to_string_lossy().into_owned())
        .filter(|v| a.get_action().takes_values() || v != "false")
        .collect();
    if !default.is_empty() {
        let _ = write!(line, " Default: {}.", ticks(default).join(", "));
    }
    let values = ticks(
        a.get_possible_values()
            .iter()
            .filter(|v| !v.is_hide_set())
            .map(|v| v.get_name().to_owned()),
    );
    if !values.is_empty() {
        let _ = write!(line, " One of {}.", values.join(", "));
    }
    line
}

fn name(a: &Arg) -> String {
    let many = if a.get_num_args().is_some_and(|r| r.max_values() > 1) { "..." } else { "" };
    let value = a.get_value_names().and_then(|n| n.first().map(ToString::to_string));
    let value = format!("<{}>{many}", value.unwrap_or_else(|| a.get_id().as_str().to_uppercase()));
    let takes = if a.get_action().takes_values() { format!(" {value}") } else { String::new() };
    match (a.get_long(), a.get_short()) {
        (Some(l), Some(sh)) => format!("`-{sh}`, `--{l}{takes}`"),
        (Some(l), None) => format!("`--{l}{takes}`"),
        _ => format!("`{value}`"),
    }
}

fn cell(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").replace('|', "\\|")
}

#[cfg(test)]
mod tests {
    use crate::out::Out;

    fn body(o: Out) -> String {
        match o {
            Out::File { body, .. } | Out::Block { body, .. } => body,
            Out::Bytes { .. } | Out::Dir { .. } => String::new(),
        }
    }

    /// Guard class: a generated reference table with a column no row fills, which only takes
    /// width from the text a reader wants. Covers every generated reference page.
    #[test]
    fn no_generated_reference_table_has_an_always_empty_column() {
        let mut bad = Vec::new();
        for (page, md) in [
            ("cli", body(super::render())),
            ("configuration", body(crate::config_md::render())),
            ("api", body(crate::api_md::render())),
        ] {
            for c in empty_columns(&md) {
                bad.push(format!("{page}: {c}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        assert_ne!(
            empty_columns("| a | b |\n| --- | --- |\n| x |  |\n"),
            [] as [std::string::String; 0]
        );
    }

    /// Every column of every Markdown table in `md` that is empty in all of its rows, as
    /// "header (table at line N)". Empty when every column carries something.
    fn empty_columns(md: &str) -> Vec<String> {
        let mut bad = Vec::new();
        let lines: Vec<&str> = md.lines().collect();
        let cells = |l: &str| -> Vec<String> {
            l.trim().trim_matches('|').split(" | ").map(|c| c.trim().to_owned()).collect()
        };
        let mut i = 0;
        while i + 1 < lines.len() {
            let delim = lines[i + 1].trim();
            if lines[i].trim_start().starts_with('|')
                && delim.starts_with('|')
                && delim.contains("---")
            {
                let head = cells(lines[i]);
                let mut filled = vec![false; head.len()];
                let mut j = i + 2;
                while j < lines.len() && lines[j].trim_start().starts_with('|') {
                    for (k, c) in cells(lines[j]).iter().enumerate() {
                        if k < filled.len() && !c.is_empty() {
                            filled[k] = true;
                        }
                    }
                    j += 1;
                }
                for (k, f) in filled.iter().enumerate() {
                    if !f {
                        bad.push(format!("{} (table at line {})", head[k], i + 1));
                    }
                }
                i = j;
            } else {
                i += 1;
            }
        }
        bad
    }
}
