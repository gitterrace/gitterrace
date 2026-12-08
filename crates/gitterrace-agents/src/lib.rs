//! Agent session transcripts, read from outside the repository and cut down to metadata.
//!
//! The only crate that opens files in an agent's own folders, and it holds no git and no HTTP.
//! A transcript holds pasted secrets and tool output, so what leaves this crate is a session's
//! id, folder, branch, time span, prompt count, one redacted snippet of the first prompt and,
//! per edit, a path, a time and one-way hashes of the added lines. No other transcript text is
//! kept.
//!
//! - [`jsonl`] is the bounded, tolerant line reader.
//! - [`claude`] turns one Claude Code transcript into a [`Session`].
//! - [`redact`] decides what a snippet may show.
//! - [`scan`] finds the transcript files of one repository under the configured roots.
//! - [`fs`] opens a file without following a link and counts what each root was asked.

pub mod claude;
pub mod fs;
pub mod jsonl;
pub mod redact;
pub mod scan;

pub use claude::{Edit, Limits, Session, is_session_id, line_hash, read_session};
pub use fs::touches;
pub use scan::{Budget, Found, SourceFile, encode_cwd, expand_roots, find, strip_verbatim};
