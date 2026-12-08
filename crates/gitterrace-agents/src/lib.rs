//! Agent session transcripts, read from outside the repository and cut down to metadata.
//!
//! The only crate that opens files in an agent's own folders, and it holds no git and no HTTP.
//! A transcript holds pasted secrets and tool output, so what leaves this crate is a session's
//! id, folder, branch, time span, prompt count, one redacted snippet of the first prompt and,
//! per edit, a path, a time and one-way hashes of the added lines. No other transcript text is
//! kept.
//!
//! - [`jsonl`] is the bounded, tolerant line reader.
//! - [`redact`] decides what a snippet may show.
//! - [`fs`] opens a file without following a link and counts what each root was asked.

pub mod fs;
pub mod jsonl;
pub mod redact;

pub use fs::touches;
