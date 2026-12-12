//! The one way generated output reaches the tree.
//!
//! A generator returns [`Out`] values and never touches the file system. [`apply`] writes them
//! ([`Mode::Write`]) or compares them with the tree ([`Mode::Check`]), so both commands run the
//! same code and a check cannot mutate the tree.
//!
//! A product that reflows generated text passes a [`Normalize`] to [`apply_with`]. It sees the
//! path and the body of every text output before the compare or the write.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// One piece of generated output. Paths are relative to the root given to [`apply`].
pub enum Out {
    /// A whole text file.
    File { path: String, body: String },
    /// A whole binary file, for example a vendored font.
    Bytes { path: String, body: Vec<u8> },
    /// A directory the generator owns outright: after a write it holds exactly these files, so a
    /// renamed or removed entry leaves no page behind. Names are relative to the directory.
    Dir {
        path: String,
        files: Vec<(String, String)>,
    },
    /// The text between `<!-- BEGIN GENERATED: <id> -->` and `<!-- END GENERATED: <id> -->` in a
    /// hand-written file.
    Block {
        path: String,
        id: String,
        body: String,
    },
}

impl Out {
    /// A whole text file.
    #[must_use]
    pub fn file(path: impl Into<String>, body: impl Into<String>) -> Self {
        Self::File {
            path: path.into(),
            body: body.into(),
        }
    }

    /// A whole binary file.
    #[must_use]
    pub fn bytes(path: impl Into<String>, body: Vec<u8>) -> Self {
        Self::Bytes {
            path: path.into(),
            body,
        }
    }

    /// A directory holding exactly `files` (name, body).
    #[must_use]
    pub fn dir(path: impl Into<String>, files: Vec<(String, String)>) -> Self {
        Self::Dir {
            path: path.into(),
            files,
        }
    }

    /// The generated block `id` of a hand-written file.
    #[must_use]
    pub fn block(path: impl Into<String>, id: impl Into<String>, body: impl Into<String>) -> Self {
        Self::Block {
            path: path.into(),
            id: id.into(),
            body: body.into(),
        }
    }
}

/// Whether [`apply`] writes the tree or only compares it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Write,
    Check,
}

/// Rewrites a text body before it is compared or written: `(path, body) -> body`. The path is
/// relative to the root, and for a [`Out::Dir`] entry it is `dir/name`.
pub type Normalize<'a> = &'a dyn Fn(&str, &str) -> String;

/// Why [`apply`] or a directory walk failed.
#[derive(Debug)]
pub enum Error {
    /// The file system refused: what was being done, to which path.
    Io {
        what: &'static str,
        path: String,
        source: io::Error,
    },
    /// A [`Out::Block`] file does not exist.
    Missing { path: String },
    /// A [`Out::Block`] marker is absent, or its END marker is.
    Marker { path: String, marker: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { what, path, source } => write!(f, "{what} {path}: {source}"),
            Self::Missing { path } => write!(f, "{path} does not exist"),
            Self::Marker { path, marker } => write!(f, "{path}: no `{marker}` marker"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Missing { .. } | Self::Marker { .. } => None,
        }
    }
}

/// The result type of this module.
pub type Result<T> = std::result::Result<T, Error>;

fn io_err(what: &'static str, path: &Path) -> impl FnOnce(io::Error) -> Error {
    let path = path.display().to_string();
    move |source| Error::Io { what, path, source }
}

/// Write `outs` or compare them with the tree, with no [`Normalize`].
///
/// # Errors
///
/// See [`apply_with`].
pub fn apply(root: &Path, outs: Vec<Out>, mode: Mode) -> Result<Vec<String>> {
    apply_with(root, outs, mode, None)
}

/// Write `outs` or compare them with the tree. Returns what differed (a file, `dir/file`, or
/// `file#block`); in [`Mode::Write`] that is also what was rewritten. [`Mode::Check`] never
/// mutates the tree.
///
/// # Errors
///
/// A [`Out::Block`] whose file or markers are missing, or an IO fault. A text file that is absent
/// or not UTF-8 counts as differing, so a generator can replace its own mangled output.
pub fn apply_with(
    root: &Path,
    outs: Vec<Out>,
    mode: Mode,
    normalize: Option<Normalize<'_>>,
) -> Result<Vec<String>> {
    let finish = |path: &str, body: String| match normalize {
        Some(f) => f(path, &body),
        None => body,
    };
    let write_mode = mode == Mode::Write;
    let mut stale = Vec::new();
    for out in outs {
        match out {
            Out::File { path, body } => {
                let body = finish(&path, body);
                let file = root.join(&path);
                if read(&file)?.as_deref() != Some(body.as_str()) {
                    if write_mode {
                        write(&file, body.as_bytes())?;
                    }
                    stale.push(path);
                }
            }
            Out::Bytes { path, body } => {
                let file = root.join(&path);
                if read_bytes(&file)?.as_deref() != Some(body.as_slice()) {
                    if write_mode {
                        write(&file, &body)?;
                    }
                    stale.push(path);
                }
            }
            Out::Dir {
                path,
                files: entries,
            } => {
                let dir = root.join(&path);
                let want: BTreeMap<String, String> = entries
                    .into_iter()
                    .map(|(name, body)| {
                        let body = finish(&format!("{path}/{name}"), body);
                        (name, body)
                    })
                    .collect();
                let have = read_tree(&dir)?;
                let mut names: Vec<&String> = want.keys().chain(have.keys()).collect();
                names.sort();
                names.dedup();
                let differing: Vec<String> = names
                    .into_iter()
                    .filter(|n| want.get(*n) != have.get(*n))
                    .map(|n| format!("{path}/{n}"))
                    .collect();
                if !differing.is_empty() && write_mode {
                    if dir.exists() {
                        std::fs::remove_dir_all(&dir).map_err(io_err("clearing", &dir))?;
                    }
                    for (name, body) in &want {
                        write(&dir.join(name), body.as_bytes())?;
                    }
                }
                stale.extend(differing);
            }
            Out::Block { path, id, body } => {
                let file = root.join(&path);
                let current = read(&file)?.ok_or_else(|| Error::Missing { path: path.clone() })?;
                let next = splice(&path, &current, &id, &finish(&path, body))?;
                if next != current {
                    if write_mode {
                        write(&file, next.as_bytes())?;
                    }
                    stale.push(format!("{path}#{id}"));
                }
            }
        }
    }
    Ok(stale)
}

/// Replace the body of block `id`. A blank line always closes a non-empty block: a block ending in
/// a list would otherwise absorb the END marker as a lazy continuation of the last item.
///
/// `path` only names the file in an error.
///
/// # Errors
///
/// [`Error::Marker`] when the BEGIN or END marker of `id` is absent.
pub fn splice(path: &str, text: &str, id: &str, body: &str) -> Result<String> {
    let begin = format!("<!-- BEGIN GENERATED: {id} -->\n");
    let end = format!("<!-- END GENERATED: {id} -->");
    let missing = |marker: &str| Error::Marker {
        path: path.to_owned(),
        marker: marker.to_owned(),
    };
    let start = text.find(&begin).ok_or_else(|| missing(begin.trim_end()))? + begin.len();
    let stop = start + text[start..].find(&end).ok_or_else(|| missing(&end))?;
    let body = body.trim_end_matches('\n');
    let filled = if body.is_empty() {
        String::new()
    } else {
        format!("{body}\n\n")
    };
    Ok(format!("{}{filled}{}", &text[..start], &text[stop..]))
}

/// The file's text, or `None` when it is absent or not UTF-8. Any other IO fault propagates.
fn read(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(io_err("reading", path)(e)),
    }
}

/// The file's bytes, or `None` when it is absent.
fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_err("reading", path)(e)),
    }
}

/// Every file under `dir`, keyed by its path relative to `dir`.
fn read_tree(dir: &Path) -> Result<BTreeMap<String, String>> {
    files(dir)?
        .into_iter()
        .map(|rel| Ok((rel.clone(), read(&dir.join(&rel))?.unwrap_or_default())))
        .collect()
}

fn write(path: &Path, contents: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_err("creating", parent))?;
    }
    std::fs::write(path, contents).map_err(io_err("writing", path))
}

/// Every file under `dir`, recursively, as sorted `/`-joined paths relative to `dir`. Hidden files
/// (`.DS_Store` and friends) are skipped, and a missing directory is empty.
///
/// # Errors
///
/// An IO fault while listing a directory entry.
pub fn files(dir: &Path) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries {
            let path = entry.map_err(io_err("reading", &current))?.path();
            if path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(rel) = path.strip_prefix(dir) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The files under `dir` with extension `ext`, as full paths.
///
/// # Errors
///
/// See [`files`].
pub fn files_with_ext(dir: &Path, ext: &str) -> Result<Vec<PathBuf>> {
    let suffix = format!(".{ext}");
    Ok(files(dir)?
        .into_iter()
        .filter(|rel| rel.ends_with(&suffix))
        .map(|rel| dir.join(rel))
        .collect())
}

/// The sorted names of the files directly in `dir` with extension `ext`.
///
/// # Errors
///
/// `dir` cannot be read.
pub fn files_in(dir: &Path, ext: &str) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(io_err("reading", dir))? {
        let name = entry
            .map_err(io_err("reading", dir))?
            .file_name()
            .to_string_lossy()
            .into_owned();
        if Path::new(&name).extension().is_some_and(|e| e == ext) {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Mode, Out, apply, apply_with, files, files_in, files_with_ext, splice};

    const PAGE: &str = "intro\n<!-- BEGIN GENERATED: a -->\nold\n<!-- END GENERATED: a -->\n\
                        middle\n<!-- BEGIN GENERATED: b -->\nkeep\n<!-- END GENERATED: b -->\n";

    const NONE: [String; 0] = [];

    #[test]
    fn splice_replaces_only_its_block_and_closes_it_with_a_blank_line() {
        let out = splice("p", PAGE, "a", "- new\n").expect("splice");
        assert!(out.contains("<!-- BEGIN GENERATED: a -->\n- new\n\n<!-- END GENERATED: a -->"));
        assert!(out.contains("keep\n<!-- END GENERATED: b -->"), "{out}");
        assert_eq!(
            splice("p", &out, "a", "- new").expect("splice"),
            out,
            "idempotent"
        );
    }

    #[test]
    fn splice_refuses_a_missing_or_unclosed_marker() {
        assert!(splice("p", PAGE, "c", "x").is_err());
        assert!(splice("p", "<!-- BEGIN GENERATED: a -->\nx\n", "a", "y").is_err());
    }

    fn walk(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).expect("read dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(walk(&path));
            } else {
                out.push((
                    path.display().to_string(),
                    std::fs::read(&path).expect("read"),
                ));
            }
        }
        out.sort();
        out
    }

    /// Check mode reports a stale file, an orphaned page in an owned directory, a stale block and
    /// a stale binary, and leaves the tree byte-identical; write mode then passes the check.
    #[test]
    fn check_reports_without_writing_and_write_converges() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/generated/pages")).expect("mkdir");
        std::fs::write(root.join("docs/generated/x.json"), "old").expect("write");
        std::fs::write(root.join("docs/generated/pages/gone.md"), "orphan").expect("write");
        std::fs::write(root.join("page.md"), PAGE).expect("write");
        std::fs::write(root.join("f.bin"), [1, 2]).expect("write");
        let outs = || {
            vec![
                Out::file("docs/generated/x.json", "new"),
                Out::dir(
                    "docs/generated/pages",
                    vec![("kept.md".to_owned(), "kept\n".to_owned())],
                ),
                Out::block("page.md", "a", "fresh"),
                Out::bytes("f.bin", vec![3, 4]),
            ]
        };

        let before = walk(root);
        let stale = apply(root, outs(), Mode::Check).expect("check");
        assert_eq!(
            stale,
            [
                "docs/generated/x.json",
                "docs/generated/pages/gone.md",
                "docs/generated/pages/kept.md",
                "page.md#a",
                "f.bin"
            ]
        );
        assert_eq!(walk(root), before, "check mode wrote to the tree");

        apply(root, outs(), Mode::Write).expect("write");
        assert_eq!(apply(root, outs(), Mode::Check).expect("check"), NONE);
        assert!(!root.join("docs/generated/pages/gone.md").exists());
        assert_eq!(std::fs::read(root.join("f.bin")).expect("read"), [3, 4]);
    }

    /// One red case per variant: a check reports the drift and the file keeps its bytes.
    #[test]
    fn check_leaves_a_stale_file_untouched() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(tmp.path().join("x.txt"), "old").expect("write");
        let outs = vec![Out::file("x.txt", "new")];
        assert_eq!(
            apply(tmp.path(), outs, Mode::Check).expect("check"),
            ["x.txt"]
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("x.txt")).expect("read"),
            "old"
        );
    }

    #[test]
    fn check_reports_a_missing_file_and_does_not_create_it() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let outs = vec![Out::file("docs/x.md", "new\n")];
        assert_eq!(
            apply(tmp.path(), outs, Mode::Check).expect("check"),
            ["docs/x.md"]
        );
        assert!(
            !tmp.path().join("docs").exists(),
            "check created a directory"
        );
    }

    #[test]
    fn check_leaves_stale_bytes_untouched() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(tmp.path().join("f.bin"), [1u8, 2]).expect("write");
        let outs = vec![Out::bytes("f.bin", vec![9u8])];
        assert_eq!(
            apply(tmp.path(), outs, Mode::Check).expect("check"),
            ["f.bin"]
        );
        assert_eq!(
            std::fs::read(tmp.path().join("f.bin")).expect("read"),
            [1, 2]
        );
    }

    #[test]
    fn check_leaves_a_stale_dir_untouched() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(tmp.path().join("d")).expect("mkdir");
        std::fs::write(tmp.path().join("d/a.txt"), "old").expect("write");
        std::fs::write(tmp.path().join("d/stale.txt"), "x").expect("write");
        let outs = vec![Out::dir("d", vec![("a.txt".to_owned(), "new".to_owned())])];
        assert_eq!(
            apply(tmp.path(), outs, Mode::Check).expect("check"),
            ["d/a.txt", "d/stale.txt"]
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("d/a.txt")).expect("read"),
            "old"
        );
        assert!(tmp.path().join("d/stale.txt").exists());
    }

    #[test]
    fn check_leaves_a_stale_block_untouched() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(tmp.path().join("README.md"), PAGE).expect("write");
        let outs = || vec![Out::block("README.md", "a", "fresh")];
        assert_eq!(
            apply(tmp.path(), outs(), Mode::Check).expect("check"),
            ["README.md#a"]
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("README.md")).expect("read"),
            PAGE
        );
        apply(tmp.path(), outs(), Mode::Write).expect("write");
        assert_eq!(apply(tmp.path(), outs(), Mode::Check).expect("check"), NONE);
    }

    #[test]
    fn a_block_in_a_missing_file_is_an_error() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let err = apply(
            tmp.path(),
            vec![Out::block("nope.md", "a", "x")],
            Mode::Check,
        );
        assert!(err.is_err());
    }

    /// A dir write removes the entry the generator no longer produces.
    #[test]
    fn dir_write_removes_a_stale_file() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(tmp.path().join("d/sub")).expect("mkdir");
        std::fs::write(tmp.path().join("d/sub/gone.txt"), "x").expect("write");
        let outs = vec![Out::dir("d", vec![("kept.txt".to_owned(), "k".to_owned())])];
        let stale = apply(tmp.path(), outs, Mode::Write).expect("write");
        assert_eq!(stale, ["d/kept.txt", "d/sub/gone.txt"]);
        assert!(!tmp.path().join("d/sub/gone.txt").exists());
        assert!(tmp.path().join("d/kept.txt").exists());
    }

    #[test]
    fn a_non_utf8_file_counts_as_drift_and_is_replaced() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(tmp.path().join("x.txt"), [0xff, 0xfe]).expect("write");
        let outs = || vec![Out::file("x.txt", "ok")];
        assert_eq!(
            apply(tmp.path(), outs(), Mode::Write).expect("write"),
            ["x.txt"]
        );
        assert_eq!(apply(tmp.path(), outs(), Mode::Check).expect("check"), NONE);
    }

    fn shout(path: &str, body: &str) -> String {
        if Path::new(path).extension().is_some_and(|e| e == "md") {
            body.to_uppercase()
        } else {
            body.to_owned()
        }
    }

    /// The hook sees every text body (file, dir entry, block) with its path, and a check compares
    /// the normalized body, so a normalized tree is not drift.
    #[test]
    fn normalize_applies_to_text_outputs_by_path() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(tmp.path().join("page.md"), PAGE).expect("write");
        let outs = || {
            vec![
                Out::file("a.md", "up"),
                Out::file("a.txt", "as is"),
                Out::dir("d", vec![("b.md".to_owned(), "dir".to_owned())]),
                Out::block("page.md", "a", "blk"),
            ]
        };
        apply_with(tmp.path(), outs(), Mode::Write, Some(&shout)).expect("write");
        let read = |p: &str| std::fs::read_to_string(tmp.path().join(p)).expect("read");
        assert_eq!(read("a.md"), "UP");
        assert_eq!(read("a.txt"), "as is");
        assert_eq!(read("d/b.md"), "DIR");
        assert!(read("page.md").contains("-->\nBLK\n\n<!-- END GENERATED: a"));
        assert_eq!(
            apply_with(tmp.path(), outs(), Mode::Check, Some(&shout)).expect("check"),
            NONE
        );
        assert_eq!(
            apply(tmp.path(), outs(), Mode::Check).expect("check").len(),
            3
        );
    }

    /// A normalizer may capture state, such as a wrap width.
    #[test]
    fn normalizer_may_capture_state() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let suffix = String::from("!");
        let add = |_: &str, body: &str| format!("{body}{suffix}");
        apply_with(
            tmp.path(),
            vec![Out::file("a.md", "x")],
            Mode::Write,
            Some(&add),
        )
        .expect("write");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("a.md")).expect("read"),
            "x!"
        );
    }

    /// No normalizer is the identity: bytes reach the file unchanged.
    #[test]
    fn no_normalizer_leaves_bytes_unchanged() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let body = "Two  spaces\n\n\n  indented \n";
        apply(tmp.path(), vec![Out::file("a.md", body)], Mode::Write).expect("write");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("a.md")).expect("read"),
            body
        );
        let again = apply_with(tmp.path(), vec![Out::file("a.md", body)], Mode::Check, None);
        assert_eq!(again.expect("check"), NONE);
    }

    /// The public `splice` takes the path for its errors and the id for its block.
    #[test]
    fn public_splice_names_the_path_in_its_error() {
        let ok = splice("p.md", PAGE, "a", "new").expect("splice");
        assert!(ok.contains("-->\nnew\n\n<!-- END GENERATED: a"));
        let err = splice("p.md", PAGE, "zz", "x").expect_err("marker");
        assert!(err.to_string().contains("p.md"));
    }

    #[test]
    fn files_walk_is_sorted_recursive_and_skips_hidden() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        std::fs::create_dir_all(root.join("b")).expect("mkdir");
        std::fs::write(root.join("z.md"), "").expect("write");
        std::fs::write(root.join("b/a.md"), "").expect("write");
        std::fs::write(root.join("b/c.txt"), "").expect("write");
        std::fs::write(root.join(".DS_Store"), "").expect("write");
        assert_eq!(files(root).expect("files"), ["b/a.md", "b/c.txt", "z.md"]);
        assert_eq!(files(&root.join("missing")).expect("files"), NONE);
        assert_eq!(
            files_with_ext(root, "md").expect("files"),
            [root.join("b/a.md"), root.join("z.md")]
        );
        assert_eq!(files_in(root, "md").expect("files"), ["z.md"]);
        assert!(files_in(&root.join("missing"), "md").is_err());
    }
}
