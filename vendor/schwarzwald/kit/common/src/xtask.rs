//! The shell of a `generate` / `check` xtask: run the generators through [`out::apply`], print one
//! line per written file or the drift, and map the result to an exit code. `generate` and `check`
//! share the call, so a check cannot pass on output that `generate` would write differently.
//!
//! The words a product prints are its own: pass them as [`Strings`].

use std::fmt;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use crate::out::{self, Mode, Normalize, Out};

/// The product's own words for the three outcomes.
#[derive(Debug, Clone, Copy)]
pub struct Strings<'a> {
    /// Printed after a write run, for example `generate: done`.
    pub done: &'a str,
    /// Printed when a check finds nothing stale, for example `generated docs: up to date`.
    pub current: &'a str,
    /// Starts the stale line, before `, run `<regen>`: <paths>`, for example `generated docs: stale`.
    pub stale: &'a str,
    /// The command that regenerates everything, for example `make docs`.
    pub regen: &'a str,
}

/// Why [`run`] stopped.
#[derive(Debug)]
pub enum Error {
    /// Writing or comparing the outputs failed.
    Out(out::Error),
    /// Writing a line to the output failed.
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Out(e) => e.fmt(f),
            Self::Io(e) => write!(f, "writing to stdout: {e}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Out(e) => Some(e),
            Self::Io(e) => Some(e),
        }
    }
}

impl From<out::Error> for Error {
    fn from(e: out::Error) -> Self {
        Self::Out(e)
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// [`run_to`] on stdout.
///
/// # Errors
///
/// See [`run_to`].
pub fn run(
    root: &Path,
    outs: Vec<Out>,
    mode: Mode,
    words: &Strings<'_>,
) -> Result<ExitCode, Error> {
    run_with(root, outs, mode, words, None)
}

/// [`run`] with a [`Normalize`] that rewrites text bodies before they are compared or written.
///
/// # Errors
///
/// See [`run_to_with`].
pub fn run_with(
    root: &Path,
    outs: Vec<Out>,
    mode: Mode,
    words: &Strings<'_>,
    normalize: Option<Normalize<'_>>,
) -> Result<ExitCode, Error> {
    run_to_with(&mut io::stdout().lock(), root, outs, mode, words, normalize)
}

/// [`run_to_with`] without a normalizer.
///
/// # Errors
///
/// See [`run_to_with`].
pub fn run_to(
    w: &mut impl Write,
    root: &Path,
    outs: Vec<Out>,
    mode: Mode,
    words: &Strings<'_>,
) -> Result<ExitCode, Error> {
    run_to_with(w, root, outs, mode, words, None)
}

/// Apply `outs` under `root` in `mode` and report on `w`: `  wrote <path>` per changed file and
/// `words.done` for a write, `words.current` or the stale line for a check. A stale check exits
/// with failure and writes nothing.
///
/// # Errors
///
/// [`Error::Out`] when the outputs cannot be applied, [`Error::Io`] when `w` fails.
pub fn run_to_with(
    w: &mut impl Write,
    root: &Path,
    outs: Vec<Out>,
    mode: Mode,
    words: &Strings<'_>,
    normalize: Option<Normalize<'_>>,
) -> Result<ExitCode, Error> {
    let differing = out::apply_with(root, outs, mode, normalize)?;
    match mode {
        Mode::Write => {
            for path in &differing {
                writeln!(w, "  wrote {path}")?;
            }
            writeln!(w, "{}", words.done)?;
            Ok(ExitCode::SUCCESS)
        }
        Mode::Check if differing.is_empty() => {
            writeln!(w, "{}", words.current)?;
            Ok(ExitCode::SUCCESS)
        }
        Mode::Check => {
            writeln!(
                w,
                "{}, run `{}`: {}",
                words.stale,
                words.regen,
                differing.join(", ")
            )?;
            Ok(ExitCode::FAILURE)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The golden strings: what a product's xtask printed before it used this shell.
    const GOLDEN: Strings<'static> = Strings {
        done: "generate: done",
        current: "generated docs: up to date",
        stale: "generated docs: stale",
        regen: "make docs",
    };

    fn go(root: &Path, outs: Vec<Out>, mode: Mode) -> (ExitCode, String) {
        let mut buf = Vec::new();
        let code = run_to(&mut buf, root, outs, mode, &GOLDEN).unwrap();
        (code, String::from_utf8(buf).unwrap())
    }

    fn ok(code: ExitCode) -> bool {
        code == ExitCode::SUCCESS
    }

    #[test]
    fn write_prints_each_wrote_line_then_done() {
        let dir = tempfile::tempdir().unwrap();
        let outs = vec![Out::file("a.md", "A\n"), Out::file("b.md", "B\n")];
        let (code, text) = go(dir.path(), outs, Mode::Write);
        assert!(ok(code));
        assert_eq!(text, "  wrote a.md\n  wrote b.md\ngenerate: done\n");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "A\n"
        );
    }

    #[test]
    fn write_of_current_files_prints_only_done() {
        let dir = tempfile::tempdir().unwrap();
        go(dir.path(), vec![Out::file("a.md", "A\n")], Mode::Write);
        let (code, text) = go(dir.path(), vec![Out::file("a.md", "A\n")], Mode::Write);
        assert!(ok(code));
        assert_eq!(text, "generate: done\n");
    }

    #[test]
    fn check_of_current_files_is_up_to_date() {
        let dir = tempfile::tempdir().unwrap();
        go(dir.path(), vec![Out::file("a.md", "A\n")], Mode::Write);
        let (code, text) = go(dir.path(), vec![Out::file("a.md", "A\n")], Mode::Check);
        assert!(ok(code));
        assert_eq!(text, "generated docs: up to date\n");
    }

    #[test]
    fn check_of_stale_files_names_them_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "old\n").unwrap();
        let outs = vec![Out::file("a.md", "A\n"), Out::file("b.md", "B\n")];
        let (code, text) = go(dir.path(), outs, Mode::Check);
        assert!(!ok(code));
        assert_eq!(text, "generated docs: stale, run `make docs`: a.md, b.md\n");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "old\n"
        );
        assert!(!dir.path().join("b.md").exists());
    }

    fn upper(_: &str, body: &str) -> String {
        body.to_uppercase()
    }

    /// The normalizer runs before the compare: a raw file is stale, a normalized one is current.
    #[test]
    fn check_compares_the_normalized_body() {
        let dir = tempfile::tempdir().unwrap();
        let outs = || vec![Out::file("a.md", "abc\n")];
        let run = |text: &str| {
            std::fs::write(dir.path().join("a.md"), text).unwrap();
            let mut buf = Vec::new();
            let code = run_to_with(
                &mut buf,
                dir.path(),
                outs(),
                Mode::Check,
                &GOLDEN,
                Some(&upper),
            );
            (code.unwrap(), String::from_utf8(buf).unwrap())
        };
        let (code, text) = run("abc\n");
        assert!(!ok(code));
        assert_eq!(text, "generated docs: stale, run `make docs`: a.md\n");
        let (code, text) = run("ABC\n");
        assert!(ok(code));
        assert_eq!(text, "generated docs: up to date\n");
    }

    /// A directory entry reaches the normalizer as `dir/name`.
    #[test]
    fn a_dir_entry_reaches_the_normalizer_as_dir_slash_name() {
        let seen = std::cell::RefCell::new(Vec::new());
        let spy = |path: &str, body: &str| {
            seen.borrow_mut().push(path.to_owned());
            body.to_owned()
        };
        let dir = tempfile::tempdir().unwrap();
        let outs = vec![Out::dir(
            "docs",
            vec![("x.md".to_owned(), "x\n".to_owned())],
        )];
        let mut buf = Vec::new();
        run_to_with(&mut buf, dir.path(), outs, Mode::Write, &GOLDEN, Some(&spy)).unwrap();
        assert_eq!(*seen.borrow(), ["docs/x.md"]);
    }

    #[test]
    fn an_apply_error_is_returned_and_prints_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let outs = vec![Out::block("missing.md", "id", "x\n")];
        let mut buf = Vec::new();
        let err = run_to(&mut buf, dir.path(), outs, Mode::Check, &GOLDEN).unwrap_err();
        assert!(matches!(err, Error::Out(_)));
        assert!(buf.is_empty());
    }

    #[test]
    fn a_failing_writer_is_an_io_error() {
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::other("closed"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let err = run_to(&mut Broken, dir.path(), vec![], Mode::Write, &GOLDEN).unwrap_err();
        assert!(matches!(err, Error::Io(_)));
        assert!(err.to_string().starts_with("writing to stdout: "));
    }
}
