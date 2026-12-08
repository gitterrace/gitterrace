//! The sessions sidecar: what the agent transcripts of this repository say, kept in
//! `.git/gitterrace/sessions` so a rescan reads only the files that changed.
//!
//! It holds, per transcript file, its size and modified time (the key) and the [`Session`] read
//! from it: ids, folder, branch, times, a redacted snippet and per edit a path, a time and
//! one-way line hashes. No other transcript text is stored. Derived from private data, so it is
//! written owner-only through `cache` like every cache file, and a decode failure of any kind is
//! a rebuild, never an error. Not a user file: a reset of the cache deletes it.
//!
//! The file is `gtsessions 1 <crc32 hex> <body length>`, a newline, then the JSON body. A whole
//! sidecar is capped, so the oldest files drop out when a machine has run many sessions.

use std::collections::HashMap;
mod link;

use std::io::{self, BufReader};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use gitterrace_agents::{Found, Limits, Session, SourceFile, read_session};
use serde::{Deserialize, Serialize};

use crate::{Index, cache};

pub use link::{CommitFacts, CommitFile, SessionMatch, link_sessions};

pub(crate) const FILE: &str = "sessions";

const MAGIC: &str = "gtsessions 1";
/// Largest sidecar written. Not configurable: a bound on a file that grows with use.
const MAX_BYTES: usize = 16 << 20;

/// One transcript file as the sidecar keeps it. A file that holds no session is kept with
/// `session: None`, so it is not read again until it changes.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    size: u64,
    mtime: i64,
    session: Option<Session>,
}

#[derive(Default, Serialize, Deserialize)]
struct Body {
    files: Vec<Entry>,
}

/// What one refresh found.
#[derive(Debug, Clone)]
pub struct SessionSet {
    pub sessions: Arc<Vec<Session>>,
    /// Files the scan budget left out.
    pub omitted: u64,
    /// Transcript files read from disk by this call, 0 when every one was still as stored.
    pub read: usize,
}

/// The files a [`SessionSet`] was built from: while they are unchanged, so is the set.
type Fingerprint = Vec<(PathBuf, u64, i64)>;

/// What this process last built for each cache folder.
type Memo = HashMap<PathBuf, (Fingerprint, Arc<Vec<Session>>)>;

fn memo() -> &'static Mutex<Memo> {
    static MEMO: OnceLock<Mutex<Memo>> = OnceLock::new();
    MEMO.get_or_init(|| Mutex::new(HashMap::new()))
}

fn encode(body: &Body) -> io::Result<Vec<u8>> {
    let json = serde_json::to_vec(body).map_err(io::Error::other)?;
    let mut out = format!("{MAGIC} {:08x} {}\n", crc32fast::hash(&json), json.len()).into_bytes();
    out.extend(json);
    Ok(out)
}

/// The decoded sidecar, `None` for anything that is not a whole one of this format.
fn decode(bytes: &[u8]) -> Option<Body> {
    let nl = bytes.iter().position(|&b| b == b'\n')?;
    let head = std::str::from_utf8(&bytes[..nl]).ok()?;
    let mut parts = head.strip_prefix(MAGIC)?.split_whitespace();
    let crc = u32::from_str_radix(parts.next()?, 16).ok()?;
    let len: usize = parts.next()?.parse().ok()?;
    let json = &bytes[nl + 1..];
    (json.len() == len && crc32fast::hash(json) == crc).then_some(())?;
    serde_json::from_slice(json).ok()
}

fn fingerprint(found: &Found) -> Fingerprint {
    found.files.iter().map(|f| (f.path.clone(), f.size, f.mtime)).collect()
}

fn read_file(f: &SourceFile, limits: &Limits) -> Option<Session> {
    let file = gitterrace_agents::fs::open_regular(&f.root, &f.path).ok()?;
    read_session(BufReader::new(file), limits).ok().flatten()
}

impl Index {
    /// The sessions of the transcript files `found`, reading only the files whose size or time
    /// differ from the sidecar and rewriting it when any did. A sidecar that cannot be read or
    /// written costs a rescan, never an error: the answer is the same, only slower.
    pub fn sessions_refresh(&self, found: &Found, limits: &Limits) -> SessionSet {
        let print = fingerprint(found);
        if let Some(sessions) = self.sessions_memo(&print) {
            return SessionSet { sessions, omitted: found.omitted, read: 0 };
        }
        let mut stored: HashMap<PathBuf, Entry> = cache::read(self.dir(), FILE)
            .ok()
            .flatten()
            .and_then(|b| decode(&b))
            .into_iter()
            .flat_map(|b| b.files)
            .map(|e| (e.path.clone(), e))
            .collect();
        let mut read = 0;
        let mut files = Vec::with_capacity(found.files.len());
        for f in &found.files {
            let kept = stored.remove(&f.path).filter(|e| (e.size, e.mtime) == (f.size, f.mtime));
            if let Some(e) = kept {
                files.push(e);
                continue;
            }
            read += 1;
            let session = read_file(f, limits);
            files.push(Entry { path: f.path.clone(), size: f.size, mtime: f.mtime, session });
        }
        if read > 0 || !stored.is_empty() {
            self.sessions_save(&files);
        }
        let sessions: Arc<Vec<Session>> =
            Arc::new(files.into_iter().filter_map(|e| e.session).collect());
        if let Ok(mut m) = memo().lock() {
            m.insert(self.dir().to_path_buf(), (print, Arc::clone(&sessions)));
        }
        SessionSet { sessions, omitted: found.omitted, read }
    }

    /// Deletes the sidecar and forgets what this process held of it. For a user who switches the
    /// feature off: nothing derived from their transcripts stays behind.
    ///
    /// # Errors
    /// When the file exists and cannot be removed.
    pub fn sessions_clear(&self) -> io::Result<()> {
        if let Ok(mut m) = memo().lock() {
            m.remove(self.dir());
        }
        cache::remove(self.dir(), FILE)
    }

    fn sessions_memo(&self, print: &Fingerprint) -> Option<Arc<Vec<Session>>> {
        let m = memo().lock().ok()?;
        m.get(self.dir()).filter(|(p, _)| p == print).map(|(_, s)| Arc::clone(s))
    }

    /// Writes the sidecar, newest files first, as many as fit under the cap. A failure is a
    /// warning: the next call rescans.
    fn sessions_save(&self, files: &[Entry]) {
        let mut body = Body { files: files.to_vec() };
        body.files.sort_by_key(|e| std::cmp::Reverse(e.mtime));
        let bytes = loop {
            match encode(&body) {
                Ok(b) if b.len() <= MAX_BYTES || body.files.len() <= 1 => break Ok(b),
                Ok(_) => body.files.truncate(body.files.len() / 2),
                Err(e) => break Err(e),
            }
        };
        let saved = bytes.and_then(|b| {
            let _lock = self.locked_for_write()?;
            cache::write_atomic(self.dir(), FILE, &b)
        });
        if let Err(e) = saved {
            crate::warn(format_args!("{FILE} was not saved ({e}): transcripts are read again"));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
