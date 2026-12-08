//! One Claude Code transcript (`~/.claude/projects/<folder>/<session>.jsonl`) as a [`Session`].
//!
//! A record holds `type`, `sessionId`, `cwd`, `gitBranch`, `timestamp` and a `message`. A prompt
//! is a `user` record whose content is text. An edit is a `tool_use` block named `Edit`, `Write`
//! or `MultiEdit` inside an `assistant` record. Every other record is skipped, as is a line that
//! is not JSON, so a format that moves on costs a link and never an error.

use std::io::{self, BufRead};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{jsonl, redact};

/// Characters of the first prompt kept for display.
const SNIPPET_CHARS: usize = 200;
/// Shortest added line that is hashed. A short line (`}`, `end`) matches everywhere, and its
/// hash would be guessable, so it is neither kept nor matched.
const MIN_LINE_CHARS: usize = 12;
/// Hashes kept for one edit. Not configurable: it bounds the sidecar, and an edit past it is
/// matched by its first lines alone.
const MAX_HASHES: usize = 400;
/// Longest folder or branch kept. Not configurable: a longer one is no real path or branch.
const MAX_FIELD_CHARS: usize = 256;

/// How much of one transcript is read.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Longest line read. A longer one (a pasted file, a big tool result) is skipped unread.
    pub max_line: usize,
    /// Bytes read from one file.
    pub max_bytes: u64,
    /// Edits kept per session. The rest are counted in [`Session::omitted_edits`].
    pub max_edits: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_line: 1 << 20, max_bytes: 64 << 20, max_edits: 5000 }
    }
}

/// One edit an agent made: where, when and what it added, as hashes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    /// The file as the agent named it, usually absolute.
    pub path: String,
    /// Unix seconds, 0 when the record has no time.
    pub ts: i64,
    /// [`line_hash`] of each added line long enough to hash.
    pub hashes: Vec<u64>,
    /// Where the record starts in the transcript file.
    pub offset: u64,
}

/// What one transcript says about a session, and nothing of its text but one snippet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub cwd: String,
    pub branch: String,
    /// First and last record time, unix seconds, 0 when none has one.
    pub start: i64,
    pub end: i64,
    pub prompts: u32,
    /// The first prompt, one line, cut and redacted by [`redact::snippet`].
    pub first_prompt: String,
    pub edits: Vec<Edit>,
    pub omitted_edits: u32,
    /// Lines over the cap and a read cut short by the byte budget.
    pub too_long: u64,
    pub cut: bool,
}

/// Whether `s` is a session id: a lowercase or uppercase hex UUID. Only such an id goes into the
/// resume command, so a crafted file name cannot put anything else on a user's clipboard.
pub fn is_session_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// The hash of one added line, `None` when it is too short to hash.
pub fn line_hash(line: &str) -> Option<u64> {
    let t = line.trim();
    (t.chars().count() >= MIN_LINE_CHARS).then(|| fnv1a(t.as_bytes()))
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// Reads one transcript. `None` when it names no valid session id.
///
/// # Errors
/// When the reader fails. A bad line never is one.
pub fn read_session<R: BufRead>(r: R, limits: &Limits) -> io::Result<Option<Session>> {
    let mut b = Builder::default();
    let counts = jsonl::for_each_line(r, limits.max_line, limits.max_bytes, |offset, line| {
        if let Ok(v) = serde_json::from_slice::<Value>(line) {
            b.take(offset, &v, limits.max_edits);
        }
    })?;
    Ok(b.finish(counts))
}

#[derive(Default)]
struct Builder {
    id: String,
    cwd: String,
    branch: String,
    start: Option<i64>,
    end: Option<i64>,
    prompts: u32,
    first_prompt: Option<String>,
    edits: Vec<Edit>,
    omitted: u32,
}

impl Builder {
    fn take(&mut self, offset: u64, v: &Value, max_edits: usize) {
        if self.id.is_empty() {
            if let Some(id) = str_at(v, "sessionId").filter(|s| is_session_id(s)) {
                id.clone_into(&mut self.id);
            }
        } else if str_at(v, "sessionId").is_some_and(|s| s != self.id) {
            // A resumed or forked file carries the records of another session: not this one's.
            return;
        }
        let ts = str_at(v, "timestamp").and_then(parse_ts);
        if let Some(t) = ts {
            self.start = Some(self.start.map_or(t, |s| s.min(t)));
            self.end = Some(self.end.map_or(t, |e| e.max(t)));
        }
        if self.cwd.is_empty() {
            self.cwd = field(v, "cwd");
        }
        if self.branch.is_empty() {
            self.branch = field(v, "gitBranch");
        }
        match str_at(v, "type") {
            Some("user") => self.prompt(v),
            Some("assistant") => self.edits(offset, ts.unwrap_or(0), v, max_edits),
            _ => {}
        }
    }

    fn prompt(&mut self, v: &Value) {
        let flagged = |k: &str| v.get(k).and_then(Value::as_bool) == Some(true);
        if flagged("isSidechain") || flagged("isMeta") {
            return;
        }
        let Some(text) = prompt_text(v) else {
            return;
        };
        self.prompts += 1;
        if self.first_prompt.is_none() {
            self.first_prompt = Some(redact::snippet(&text, SNIPPET_CHARS));
        }
    }

    fn edits(&mut self, offset: u64, ts: i64, v: &Value, max_edits: usize) {
        let Some(blocks) = v.pointer("/message/content").and_then(Value::as_array) else {
            return;
        };
        for block in blocks {
            if str_at(block, "type") != Some("tool_use") {
                continue;
            }
            let Some(input) = block.get("input") else {
                continue;
            };
            let Some(path) = str_at(input, "file_path") else {
                continue;
            };
            let Some(texts) = added_texts(str_at(block, "name"), input) else {
                continue;
            };
            if self.edits.len() >= max_edits {
                self.omitted += 1;
                continue;
            }
            self.edits.push(Edit { path: path.to_owned(), ts, hashes: hashes(&texts), offset });
        }
    }

    fn finish(self, counts: jsonl::Counts) -> Option<Session> {
        (!self.id.is_empty()).then(|| Session {
            id: self.id,
            cwd: self.cwd,
            branch: self.branch,
            start: self.start.unwrap_or(0),
            end: self.end.unwrap_or(0),
            prompts: self.prompts,
            first_prompt: self.first_prompt.unwrap_or_default(),
            edits: self.edits,
            omitted_edits: self.omitted,
            too_long: counts.too_long,
            cut: counts.cut,
        })
    }
}

fn str_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn field(v: &Value, key: &str) -> String {
    str_at(v, key).unwrap_or("").chars().take(MAX_FIELD_CHARS).collect()
}

/// The text of a prompt: a user record whose content is text, not a tool result, a command echo
/// or an interruption notice.
fn prompt_text(v: &Value) -> Option<String> {
    let text = match v.pointer("/message/content")? {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => {
            if blocks.iter().any(|b| str_at(b, "type") == Some("tool_result")) {
                return None;
            }
            let parts: Vec<&str> = blocks
                .iter()
                .filter(|b| str_at(b, "type") == Some("text"))
                .filter_map(|b| str_at(b, "text"))
                .collect();
            parts.join(" ")
        }
        _ => return None,
    };
    let t = text.trim();
    let echo = t.starts_with("<command-") || t.starts_with("<local-command");
    (!t.is_empty() && !echo && !t.starts_with("[Request interrupted")).then(|| t.to_owned())
}

/// The text a tool call put into a file, `None` for a tool that is not an edit.
fn added_texts<'a>(name: Option<&str>, input: &'a Value) -> Option<Vec<&'a str>> {
    match name? {
        "Edit" => Some(str_at(input, "new_string").into_iter().collect()),
        "Write" => Some(str_at(input, "content").into_iter().collect()),
        "MultiEdit" => Some(
            input
                .get("edits")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|e| str_at(e, "new_string")).collect())
                .unwrap_or_default(),
        ),
        _ => None,
    }
}

fn hashes(texts: &[&str]) -> Vec<u64> {
    let mut out = Vec::new();
    for h in texts.iter().flat_map(|t| t.lines()).filter_map(line_hash) {
        if out.len() < MAX_HASHES && !out.contains(&h) {
            out.push(h);
        }
    }
    out
}

/// Unix seconds of `2026-11-19T23:35:07.795Z` (the fraction and the zone letter are ignored: the
/// writer always uses UTC).
fn parse_ts(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let shaped = bytes.len() >= 19
        && [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')]
            .iter()
            .all(|(at, sep)| bytes[*at] == *sep);
    if !shaped {
        return None;
    }
    let num = |from: usize, to: usize| -> Option<i64> {
        let digits = text.get(from..to)?;
        digits.bytes().all(|c| c.is_ascii_digit()).then(|| digits.parse().ok())?
    };
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hour, minute, second) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second)
}

/// Days since 1970-01-01 of a civil date: the era algorithm, exact for every proleptic
/// Gregorian date.
const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests;
