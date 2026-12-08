//! Finding the transcript files of one repository.
//!
//! Claude Code keeps a folder per working
//! directory, named by the directory with every character but letters and digits turned into
//! `-`, so the folders to read are computed from the repository's own directories and never
//! listed from the root: another project's transcripts are not even seen.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use gitterrace_types::home::expand_tilde;

use crate::claude::is_session_id;
use crate::fs::note;

/// How much one scan may take on.
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    /// Files handed back, newest first.
    pub max_files: usize,
    /// Bytes of all handed-back files together.
    pub max_bytes: u64,
    /// Largest single file. A bigger one is counted as omitted and never opened.
    pub max_file_bytes: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Self { max_files: 2000, max_bytes: 256 << 20, max_file_bytes: 64 << 20 }
    }
}

/// One transcript file and what it looked like when it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// The configured root it was found under.
    pub root: PathBuf,
    pub path: PathBuf,
    pub size: u64,
    /// Modified time, unix seconds.
    pub mtime: i64,
}

/// The files of one scan, and how many were left out by the budget.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub files: Vec<SourceFile>,
    pub omitted: u64,
}

/// `p` without the `\\?\` (or `\\?\UNC\`) prefix of a Windows canonical path. Claude Code names
/// its folders after the directory it was started in, which never has the prefix.
pub fn strip_verbatim(p: &str) -> String {
    if let Some(unc) = p.strip_prefix("\\\\?\\UNC\\") {
        return format!("\\\\{unc}");
    }
    p.strip_prefix("\\\\?\\").unwrap_or(p).to_owned()
}

/// The folder name Claude Code gives a working directory: `C:\Users\me\repo` is
/// `C--Users-me-repo`, also when `dir` is the canonical `\\?\C:\...` form.
pub fn encode_cwd(dir: &Path) -> String {
    let text = strip_verbatim(&dir.to_string_lossy());
    text.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// The roots of `agents.roots` as paths: a leading `~/` against `home` and nothing else, no
/// variable and no `~user` (`~\` also on Windows). A root that is not absolute afterwards is
/// dropped.
pub fn expand_roots(roots: &[String], home: &Path) -> Vec<PathBuf> {
    roots
        .iter()
        .filter(|r| {
            r.starts_with("~/") || (cfg!(windows) && r.starts_with("~\\")) || !r.starts_with('~')
        })
        .map(|r| expand_tilde(r, home))
        .filter(|p| p.is_absolute())
        .collect()
}

/// The transcripts of the working directories `dirs` under `roots`, newest first.
///
/// `dirs` are the repository and its linked worktrees. The result stays within `budget`. A
/// folder that is missing or is a link is skipped, and so is any entry that is not a regular
/// `<session id>.jsonl`.
pub fn find(roots: &[PathBuf], dirs: &[PathBuf], budget: &Budget) -> Found {
    let mut all = Vec::new();
    let mut omitted = 0u64;
    for root in roots {
        let mut folders: Vec<PathBuf> = dirs.iter().map(|d| root.join(encode_cwd(d))).collect();
        folders.sort();
        folders.dedup();
        for folder in folders {
            list(root, &folder, budget, &mut all, &mut omitted);
        }
    }
    all.sort_by(|a, b| b.mtime.cmp(&a.mtime).then_with(|| a.path.cmp(&b.path)));
    let mut bytes = 0u64;
    let mut files = Vec::new();
    for f in all {
        if files.len() >= budget.max_files || bytes.saturating_add(f.size) > budget.max_bytes {
            omitted += 1;
            continue;
        }
        bytes += f.size;
        files.push(f);
    }
    Found { files, omitted }
}

fn list(root: &Path, folder: &Path, budget: &Budget, out: &mut Vec<SourceFile>, omitted: &mut u64) {
    note(root);
    if !fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir()) {
        return;
    }
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    // Enough entries to fill the budget several times over: a folder of a million files is
    // not walked to its end.
    let cap = budget.max_files.saturating_mul(8);
    for (n, entry) in entries.flatten().enumerate() {
        if n >= cap {
            *omitted += 1;
            continue;
        }
        let name = entry.file_name();
        let Some(stem) = name.to_str().and_then(|n| n.strip_suffix(".jsonl")) else {
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !is_session_id(stem) || !meta.is_file() {
            continue;
        }
        if meta.len() > budget.max_file_bytes {
            *omitted += 1;
            continue;
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .and_then(|d| i64::try_from(d.as_secs()).ok())
            .unwrap_or(0);
        out.push(SourceFile {
            root: root.to_path_buf(),
            path: entry.path(),
            size: meta.len(),
            mtime,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gitterrace_testkit::transcripts::{SESSION, Transcripts, user};

    use super::{Budget, encode_cwd, expand_roots, find};
    use crate::fs::touches;

    const OTHER: &str = "11111111-2222-3333-4444-555555555555";

    fn line() -> Vec<String> {
        vec![user(SESSION, "/w/repo", "main", "2026-11-19T23:35:07.795Z", "hi")]
    }

    #[test]
    fn a_working_directory_becomes_the_folder_name_claude_uses() {
        assert_eq!(encode_cwd(Path::new("/home/dev/.agent/work")), "-home-dev--agent-work");
    }

    #[test]
    fn a_windows_working_directory_is_named_without_its_verbatim_prefix() {
        assert_eq!(encode_cwd(Path::new("C:\\Users\\me\\repo")), "C--Users-me-repo");
        assert_eq!(encode_cwd(Path::new("\\\\?\\C:\\Users\\me\\repo")), "C--Users-me-repo");
        assert_eq!(encode_cwd(Path::new("\\\\?\\UNC\\srv\\share\\r")), "--srv-share-r");
    }

    #[test]
    fn only_the_folders_of_the_repository_directories_are_read() {
        let t = Transcripts::new();
        let mine = t.write(&encode_cwd(Path::new("/w/repo")), SESSION, &line());
        let wt = t.write(&encode_cwd(Path::new("/w/repo/.wt/x")), OTHER, &line());
        t.write(&encode_cwd(Path::new("/w/repo2")), SESSION, &line());
        t.write(&encode_cwd(Path::new("/w/other")), SESSION, &line());
        let dirs = [PathBuf::from("/w/repo"), PathBuf::from("/w/repo/.wt/x")];
        let found = find(&[t.root().to_path_buf()], &dirs, &Budget::default());
        let mut paths: Vec<_> = found.files.iter().map(|f| f.path.clone()).collect();
        paths.sort();
        let mut want = vec![mine, wt];
        want.sort();
        assert_eq!(paths, want);
        assert_eq!(found.omitted, 0);
    }

    #[test]
    fn entries_that_are_not_regular_session_files_are_skipped() {
        let t = Transcripts::new();
        let folder = encode_cwd(Path::new("/w/repo"));
        let real = t.write(&folder, SESSION, &line());
        let dir = real.parent().expect("folder").to_path_buf();
        std::fs::write(dir.join("notes.jsonl"), "{}").expect("write");
        std::fs::write(dir.join(format!("{OTHER}.txt")), "{}").expect("write");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, dir.join(format!("{OTHER}.jsonl"))).expect("symlink");
        let found =
            find(&[t.root().to_path_buf()], &[PathBuf::from("/w/repo")], &Budget::default());
        assert_eq!(found.files.len(), 1);
        assert_eq!(found.files[0].path, real);
    }

    #[test]
    fn the_budget_keeps_the_newest_and_counts_the_rest() {
        let t = Transcripts::new();
        let folder = encode_cwd(Path::new("/w/repo"));
        t.write(&folder, SESSION, &line());
        t.write(&folder, OTHER, &line());
        let dirs = [PathBuf::from("/w/repo")];
        let roots = [t.root().to_path_buf()];
        let one = Budget { max_files: 1, ..Budget::default() };
        let found = find(&roots, &dirs, &one);
        assert_eq!((found.files.len(), found.omitted), (1, 1));
        let tiny = Budget { max_file_bytes: 3, ..Budget::default() };
        let found = find(&roots, &dirs, &tiny);
        assert_eq!((found.files.len(), found.omitted), (0, 2), "a big file is never listed");
    }

    #[test]
    fn nothing_is_touched_for_a_root_nobody_scans() {
        let t = Transcripts::new();
        assert_eq!(touches(t.root()), 0);
        assert_eq!(find(&[], &[PathBuf::from("/w/repo")], &Budget::default()).files.len(), 0);
        assert_eq!(touches(t.root()), 0);
        find(&[t.root().to_path_buf()], &[PathBuf::from("/w/repo")], &Budget::default());
        assert_eq!(touches(t.root()), 1);
    }

    #[test]
    fn roots_expand_a_leading_tilde_only() {
        // Absolute on this platform: a temp folder, not a hard-coded `/abs/x`.
        let tmp = tempfile::tempdir().expect("tmp");
        let home = tmp.path().join("me");
        let abs = tmp.path().join("abs").join("x");
        let abs_text = abs.to_string_lossy().into_owned();
        let roots: Vec<String> =
            ["~/.claude/projects", &abs_text, "$HOME/x", "~other/x", "rel/x", "~"]
                .map(str::to_owned)
                .to_vec();
        let got = expand_roots(&roots, &home);
        assert_eq!(got, [home.join(".claude/projects"), abs]);
    }
}
