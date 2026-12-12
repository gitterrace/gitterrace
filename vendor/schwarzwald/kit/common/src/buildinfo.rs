//! Version stamp for a binary, computed from git in a `build.rs`.
//!
//! An exact tag gives `v{base}`; otherwise `v{base}-{sha}` with `-dirty` appended when the tree
//! has uncommitted changes. Outside a git checkout it is `v{base}`.

use std::process::Command;

/// The version string for `base` given what git says about `HEAD`.
#[must_use]
fn format_version(base: &str, on_tag: bool, hash: Option<&str>, dirty: bool) -> String {
    match (on_tag, hash, dirty) {
        (false, Some(h), true) => format!("v{base}-{h}-dirty"),
        (false, Some(h), false) => format!("v{base}-{h}"),
        _ => format!("v{base}"),
    }
}

fn git_ok(args: &[&str]) -> Option<Vec<u8>> {
    Command::new("git")
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout)
}

/// The version string for `base`, asking git about the current directory.
#[must_use]
fn version_string(base: &str) -> String {
    let on_tag = git_ok(&["describe", "--exact-match", "--tags", "HEAD"]).is_some();
    let hash = git_ok(&["rev-parse", "--short", "HEAD"])
        .map(|o| String::from_utf8_lossy(&o).trim().to_owned())
        .filter(|s| !s.is_empty());
    let dirty = git_ok(&["status", "--porcelain"]).is_some_and(|o| !o.is_empty());
    format_version(base, on_tag, hash.as_deref(), dirty)
}

/// Emit the `cargo:` directives that set `env_name` to the version for the calling crate.
///
/// A non-blank `env_name` already in the environment wins, so a release build can pin the string.
/// Call from `main` in `build.rs`; the crate version is read from `CARGO_PKG_VERSION`.
///
/// # Panics
///
/// Panics when `CARGO_PKG_VERSION` is unset, which cargo always sets for a build script.
#[expect(
    clippy::print_stdout,
    reason = "cargo build-script directives are protocol on stdout"
)]
pub fn emit(env_name: &str) {
    let base = std::env::var("CARGO_PKG_VERSION").expect("cargo sets CARGO_PKG_VERSION");
    let version = match std::env::var(env_name) {
        Ok(v) if !v.trim().is_empty() => v,
        _ => version_string(&base),
    };
    println!("cargo:rustc-env={env_name}={version}");
    println!("cargo:rerun-if-env-changed={env_name}");
    if let Some(dir) = git_ok(&["rev-parse", "--git-dir"]) {
        let dir = String::from_utf8_lossy(&dir).trim().to_owned();
        println!("cargo:rerun-if-changed={dir}/HEAD");
        println!("cargo:rerun-if-changed={dir}/refs/");
        println!("cargo:rerun-if-changed={dir}/packed-refs");
    }
}

#[cfg(test)]
mod tests {
    use crate::buildinfo::format_version;

    #[test]
    fn a_tag_wins_over_hash_and_dirty() {
        assert_eq!(format_version("1.2.0", true, Some("abc"), true), "v1.2.0");
    }

    #[test]
    fn off_tag_appends_hash_then_dirty() {
        assert_eq!(
            format_version("1.2.0", false, Some("abc"), false),
            "v1.2.0-abc"
        );
        assert_eq!(
            format_version("1.2.0", false, Some("abc"), true),
            "v1.2.0-abc-dirty"
        );
    }

    #[test]
    fn no_git_gives_the_bare_version() {
        assert_eq!(format_version("1.2.0", false, None, true), "v1.2.0");
    }
}
