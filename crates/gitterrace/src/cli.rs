//! The command line: flags and subcommands. Kept free of crate items so `xtask` can include it.

use std::{net::SocketAddr, path::PathBuf};

use clap::{Parser, Subcommand};

/// Browse a git repository in your browser, offline.
#[derive(Parser)]
#[expect(clippy::struct_excessive_bools, reason = "each bool is its own command line switch")]
#[command(version = option_env!("GITTERRACE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")))]
pub(crate) struct Cli {
    /// Repositories to serve (any path inside one), or folders to search
    /// `multi.depth` levels deep (2 by default). Other commands use the first.
    #[arg(default_value = ".", global = true, num_args = 1..)]
    pub(crate) paths: Vec<PathBuf>,
    /// Address to listen on. Local only by default. Overrides `server.addr`.
    #[arg(long, global = true, help_heading = "Server")]
    pub(crate) addr: Option<SocketAddr>,
    /// Do not watch for changes: no live updates, and a restart or reload picks up new commits.
    /// Overrides `watch.enabled`.
    #[arg(long, global = true, help_heading = "Server")]
    pub(crate) no_watch: bool,
    /// Folder holding `config.toml` (and `actions.toml`). Default: the XDG config folder.
    #[arg(long, global = true, value_name = "DIR", help_heading = "Configuration")]
    pub(crate) config: Option<PathBuf>,
    /// Never run user actions, even when `actions.toml` declares some.
    #[arg(long, global = true, help_heading = "Configuration")]
    pub(crate) no_actions: bool,
    /// Serve read-only to other machines: committed history only. Required with any `--addr`
    /// that is not loopback. Overrides `server.is_public`.
    #[arg(long, global = true, help_heading = "Server")]
    pub(crate) public: bool,
    /// Open the compare page for `A..B` (commits in B that A lacks) or `A...B` (since B left A,
    /// from their merge base) in the first repository, starting a server if needed. An empty
    /// side is `HEAD`. Combine with `--print` to print the URL.
    #[arg(long = "ref", value_name = "A..B")]
    pub(crate) range: Option<String>,
    /// With `--ref`: print the URL instead of opening a browser.
    #[arg(long, requires = "range")]
    pub(crate) print: bool,
    #[command(subcommand)]
    pub(crate) command: Option<Command>,
}

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Action {
    /// Write the unit to stdout.
    Print,
    /// Write the unit file and show how to enable it.
    Install,
    /// Remove the unit file this command wrote.
    Uninstall,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Serve the repository in the browser (the default).
    Serve,
    /// Print the effective configuration and where each value comes from.
    Config,
    /// Run a read-only MCP server over stdio for agents.
    ///
    /// Reads the repositories the paths name (folders are searched as for `serve`). With
    /// `--served` it also reads every repository served before, such as those of a running
    /// server. Tools then take a `repo` name from `list_repos`.
    Mcp {
        /// Also read the repositories served before (the registry a running server keeps).
        #[arg(long)]
        served: bool,
    },
    /// Print one insight of the first repository as JSON, or list them.
    ///
    /// The output is the numbers of the web pages, `/api/v1/insights/{name}` and the MCP
    /// `insight` tool, byte for byte. Reads the repository of the current folder, offline.
    Insights {
        /// The insight to compute. Omit it to list every insight.
        name: Option<String>,
        /// Branch, tag, sha or HEAD. Default HEAD.
        #[arg(long, help_heading = "Filter")]
        rev: Option<String>,
        /// `1w`, `1m`, `3m`, `1y` or `all` (default).
        #[arg(long, help_heading = "Filter")]
        period: Option<String>,
        /// Commit filter, as the web pages' text, for example `author:ann !merge`.
        #[arg(long, help_heading = "Filter")]
        q: Option<String>,
        /// `kind` (default) or `scope`, for the label insights.
        #[arg(long, help_heading = "Per insight")]
        label: Option<String>,
        /// `commits` (default), `added`, `deleted` or `net`, for `contributors`.
        #[arg(long, help_heading = "Per insight")]
        metric: Option<String>,
        /// Most rows, for the insights that list rows.
        #[arg(long, help_heading = "Per insight")]
        limit: Option<usize>,
        #[command(flatten)]
        coupling: CouplingArgs,
        /// List as JSON too. An insight is always printed as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Open a `gitterrace://` or `/go` permalink in the browser, starting a server if needed.
    ///
    /// The clone is found among repositories served before and under `links.roots`. An
    /// unknown repository exits 2, with no clone and no network.
    Open {
        /// `gitterrace://<id>/<sha>[/<path>][#L<a>-L<b>]`, an `http(s)://.../go/...` URL or a
        /// bare `/go/...` path.
        link: String,
        /// Print the URL instead of opening a browser.
        #[arg(long)]
        print: bool,
    },
    /// Open the running server in the browser as its owner, so actions and settings can write.
    ///
    /// Pages are readable by any user of this machine over loopback, so writes need proof only
    /// you hold: this reads the secret in your 0600 state file and opens a one-time link that
    /// sets a session cookie. `--print` prints the link instead (it works once, for a minute).
    Launch {
        /// Print the link instead of opening a browser.
        #[arg(long)]
        print: bool,
    },
    /// Take a repository off the running server. Its pages then answer 404.
    ///
    /// The opposite of serving a repository while a server already runs: the server on
    /// `server.addr` is found and checked the same way. The on-disk index stays, so serving it
    /// again is fast. The last repository stays served.
    Remove {
        /// A path inside the repository, or its URL name. Default: the current repository.
        target: Option<String>,
    },
    /// Register (or with `--uninstall` remove) this program as the `gitterrace://` link handler.
    ///
    /// Opt-in. macOS writes `~/Applications/gitterrace-open.app`, Linux a `.desktop` file, and
    /// WSL and Windows only print the steps. It prints exactly what it wrote.
    InstallHandler {
        /// Remove what a previous install wrote.
        #[arg(long)]
        uninstall: bool,
    },
    /// Run the server at login, as a systemd user unit or launchd agent.
    ///
    /// The unit runs this program with the given paths (made absolute) and `--addr` if set,
    /// restarts on failure and logs to journald (Linux) or `~/Library/Logs/gitterrace.log`
    /// (macOS). It never sets `--public`. `uninstall` removes only a file this command wrote.
    /// Windows is not supported.
    Service {
        /// `print` the unit, `install` it, or `uninstall` it.
        action: Action,
        /// With `install` or `uninstall`: also run the enable/start (or stop) command.
        #[arg(long)]
        now: bool,
    },
    /// Write a documented `config.toml` and the pre-filled `actions.toml` to the config folder.
    ///
    /// `config.toml` is a template with every setting commented out at its default. `actions.toml`
    /// has the Send to targets and example actions. Those that need your own settings start
    /// switched off. An existing file is kept as it is. To start over, move the file away and
    /// run this again.
    Init,
    /// Write a static copy of the site to a folder, for sharing or hosting.
    ///
    /// A folder an earlier export made is replaced whole. Any other non-empty folder is refused
    /// without `--force`, and so are a symlink and a folder holding a repository being
    /// exported. An export folder that records no ownership is refused: remove it and export
    /// again.
    Export {
        /// Folder to write into (created if missing). Default: `./gitterrace-export`. Give it
        /// first, before any repositories: `export site repo1 repo2`.
        out: Option<PathBuf>,
        /// Write into a non-empty folder that no earlier export made. Its files are kept, a
        /// file in the site's way is replaced, a folder in its way fails the export. Later
        /// exports replace only what an export put there.
        #[arg(long)]
        force: bool,
        /// Newest commits to include as pages.
        #[arg(long, value_name = "N", default_value_t = 500, help_heading = "Size limits")]
        commits: usize,
        /// Largest file to include as a page, in KiB. Larger files are left out of the export.
        #[arg(long, value_name = "KIB", default_value_t = 512, help_heading = "Size limits")]
        file_kb: u64,
        /// Most pages to write, folded diff fragments included. Overrides
        /// `limits.export_pages`. Unset, every page in scope is written. Past a set cap the
        /// export stops and writes nothing.
        #[arg(long, value_name = "N", help_heading = "Size limits",
            value_parser = clap::value_parser!(u64).range(1..=10_000_000))]
        export_pages: Option<u64>,
        /// Print no progress. Progress goes to stderr: one updating line on a terminal, a
        /// line every few seconds otherwise.
        #[arg(long, short)]
        quiet: bool,
        /// Credit a repository that is someone else's project (a demo), as `name=url`: its
        /// pages name and link it in the snapshot banner. `name` is the repository's folder
        /// name. Repeat it for several repositories.
        #[arg(long, value_name = "NAME=URL")]
        project: Vec<String>,
    },
}

/// The options only the `coupling` and `knowledge_risk` insights read.
#[derive(clap::Args, Debug, Clone, Default)]
pub struct CouplingArgs {
    /// Focus file, for `coupling`.
    #[arg(long, help_heading = "Per insight")]
    pub path: Option<String>,
    /// Shared commits a pair needs, for `coupling`. Default 3.
    #[arg(long = "support", help_heading = "Per insight")]
    pub min_support: Option<usize>,
    /// `1` lists pairs across directories too, for `coupling`.
    #[arg(long, help_heading = "Per insight")]
    pub cross_dir: Option<String>,
    /// The person to report, for `knowledge_risk`. `--path` drills a directory.
    #[arg(long, help_heading = "Per insight")]
    pub author: Option<String>,
}

impl CouplingArgs {
    /// `params` with these options set.
    pub fn apply(self, params: gitterrace_api::Params) -> gitterrace_api::Params {
        params.coupling(self.path, self.min_support, self.cross_dir).author(self.author)
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory as _;

    /// A flag that names a config key is that key with dashes, and no flag says `max`. A flag
    /// naming a key under any other spelling, or a new `--max-*`, fails here.
    #[test]
    fn flags_mirror_their_config_keys() {
        let keys = gitterrace_config::keys();
        let mut bad = Vec::new();
        let root = super::Cli::command();
        let mut cmds = vec![root.clone()];
        cmds.extend(root.get_subcommands().cloned());
        for c in &cmds {
            for a in c.get_arguments() {
                let Some(long) = a.get_long() else { continue };
                let help = a.get_help().map(ToString::to_string).unwrap_or_default();
                if long.split('-').any(|w| w == "max" || w == "min") {
                    bad.push(format!("--{long}: says max"));
                }
                // `Overrides `section.key`` in the help names the key the flag sets.
                for k in keys.iter().filter(|k| help.contains(&format!("`{}`", k.id))) {
                    if help.contains("Overrides")
                        && !gitterrace_config::naming::flag_fits(long, k.id)
                    {
                        bad.push(format!("--{long} sets {} against the naming rule", k.id));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
