//! The `[agents]` rules that are not a plain value: which transcript roots are acceptable and
//! whether the feature runs at all.

use std::path::Path;

use crate::Config;

/// Why `root` cannot name a transcript folder, `None` when it can. Only a leading `~/` is
/// expanded (later, by the reader), so `$HOME/x`, `~other` and `x/y` are refused rather than
/// guessed at.
pub(crate) fn root_problem(root: &str) -> Option<String> {
    let rest = root
        .strip_prefix("~/")
        .or_else(|| cfg!(windows).then(|| root.strip_prefix("~\\")).flatten());
    let abs = rest.is_some_and(|r| !r.is_empty()) || Path::new(root).is_absolute();
    if !abs {
        return Some(format!(
            "{root:?}: expected an absolute path or one starting with ~/ (no other expansion)"
        ));
    }
    if root.contains('\0') || root.split(['/', '\\']).any(|p| p == "..") {
        return Some(format!("{root:?}: must not contain `..` or a NUL"));
    }
    None
}

impl Config {
    /// Whether transcripts may be read at all: the file says so and the server is not public.
    pub const fn agents_on(&self) -> bool {
        self.agents.enabled && !self.server.is_public
    }
}

#[cfg(test)]
mod tests {
    use crate::{Config, parse};

    #[test]
    fn agents_are_off_by_default() {
        let c = Config::default();
        assert!(!c.agents.enabled);
        assert!(!c.agents_on());
        assert_eq!(c.agents.roots, ["~/.claude/projects"]);
    }

    #[test]
    fn public_server_never_reads_transcripts() {
        let c =
            parse("[server]\nis_public = true\n[agents]\nenabled = true\n").expect("parse").config;
        assert!(c.agents.enabled && !c.agents_on());
        let c = parse("[agents]\nenabled = true\n").expect("parse").config;
        assert!(c.agents_on());
    }

    #[test]
    fn roots_take_tilde_and_absolute_paths_only() {
        // An absolute path of this platform: `/var/agents` is not one on Windows.
        let tmp = tempfile::tempdir().expect("tmp");
        let abs = tmp.path().join("agents").to_string_lossy().into_owned();
        for ok in ["~/.claude/projects", abs.as_str()] {
            let t = format!("[agents]\nroots = [{ok:?}]\n");
            assert!(parse(&t).is_ok(), "{ok}");
        }
        for bad in ["projects", "$HOME/x", "~other/x", "~", "~/", "./x", "/a/../b", "%APPDATA%/x"] {
            let t = format!("[agents]\nroots = [{bad:?}]\n");
            let e = parse(&t).expect_err(bad);
            assert!(e.to_string().contains("agents.roots"), "{bad}: {e}");
        }
    }
}
