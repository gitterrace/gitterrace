//! Linking sessions to a commit by what the commit added, never by capture: an edit of a session
//! and a line of the commit match when the file and the hash of the line are the same. The
//! confidence says how much of the commit the session accounts for.

use std::collections::{HashMap, HashSet};

use gitterrace_agents::{Session, line_hash, strip_verbatim};
use gitterrace_git::{ChangeKind, CommitDetail, LineKind};
use gitterrace_types::api::SessionConfidence;

/// An edit is older than its commit; the slack covers clock skew and the seconds between the
/// last edit and `git commit`.
const SLACK_SECS: i64 = 300;
/// Sessions listed for one commit. Not configurable: the API documents at most 5.
const MAX_LINKS: usize = 5;
/// Most of the commit's added lines, and the fewest matched ones, that make a link `exact`.
const EXACT_PERCENT: u32 = 90;
const EXACT_MIN_LINES: u32 = 2;
/// Matched lines that make a link `partial`: this share of the commit's, or this many lines.
const PARTIAL_PERCENT: u32 = 25;
const PARTIAL_MIN_LINES: u32 = 3;

/// What the matcher needs of a commit, apart from git.
#[derive(Debug, Clone, Default)]
pub struct CommitFacts {
    /// Committer time, seconds since the Unix epoch.
    pub time: i64,
    /// Committer time of the first parent: the commit's work began after it.
    pub parent_time: Option<i64>,
    /// The repository and its linked worktrees as absolute paths, so an edit by an absolute path
    /// is read against the repository's own.
    pub dirs: Vec<String>,
    pub files: Vec<CommitFile>,
}

/// One file of the commit with the hashes of the lines it added.
#[derive(Debug, Clone, Default)]
pub struct CommitFile {
    pub path: String,
    pub hashes: Vec<u64>,
}

/// A session and how much of the commit it accounts for.
#[derive(Debug)]
pub struct SessionMatch<'a> {
    pub session: &'a Session,
    pub confidence: SessionConfidence,
    /// Added lines of the commit found in the session's edits.
    pub matched: u32,
    /// Added lines of the commit that are long enough to match.
    pub total: u32,
}

impl CommitFacts {
    /// The facts of `detail`: text files that were not deleted, with the hash of each added line.
    #[must_use]
    pub fn from_detail(detail: &CommitDetail, parent_time: Option<i64>, dirs: &[String]) -> Self {
        let files = detail
            .files
            .iter()
            .filter(|f| !f.binary && f.kind != ChangeKind::Deleted)
            .map(|f| {
                let mut hashes: Vec<u64> = f
                    .hunks
                    .iter()
                    .flat_map(|h| &h.lines)
                    .filter(|l| l.kind == LineKind::Added)
                    .filter_map(|l| line_hash(&l.text))
                    .collect();
                hashes.sort_unstable();
                hashes.dedup();
                CommitFile { path: f.path.clone(), hashes }
            })
            .collect();
        Self {
            time: detail.summary.committer.time,
            parent_time,
            dirs: dirs.iter().map(|d| slashed(d)).collect(),
            files,
        }
    }

    /// `path` read against the repository's folders: the part below one of them that is a file of
    /// the commit, with `/` between its parts as git writes it. Every folder is tried, since a
    /// worktree sits below the main folder.
    fn relative(&self, path: &str, wanted: &HashMap<&str, &[u64]>) -> Option<String> {
        let path = slashed(path);
        self.dirs.iter().find_map(|d| {
            let d = slashed(d);
            below(&path, &d).filter(|r| wanted.contains_key(r)).map(str::to_owned)
        })
    }
}

/// `p` with `/` for `\` and without the `\\?\` prefix Windows canonical paths carry, which an
/// agent never writes, and without a trailing separator.
fn slashed(p: &str) -> String {
    strip_verbatim(p).replace('\\', "/").trim_end_matches('/').to_owned()
}

/// The part of `path` below the folder `dir`, both from [`slashed`]. A Windows path (a drive
/// letter or a share) is compared without regard to case, as the file system does.
fn below<'p>(path: &'p str, dir: &str) -> Option<&'p str> {
    let windows = dir.starts_with("//") || dir.as_bytes().get(1) == Some(&b':');
    let head = path.get(..dir.len())?;
    let same = if windows { head.eq_ignore_ascii_case(dir) } else { head == dir };
    same.then(|| path[dir.len()..].strip_prefix('/')).flatten()
}

/// The sessions that may have produced the commit, best first, at most `MAX_LINKS` (5). A session
/// that edited nothing of the commit is not listed.
pub fn link_sessions<'a>(sessions: &'a [Session], facts: &CommitFacts) -> Vec<SessionMatch<'a>> {
    let wanted: HashMap<&str, &[u64]> =
        facts.files.iter().map(|f| (f.path.as_str(), f.hashes.as_slice())).collect();
    let total = u32::try_from(wanted.values().map(|h| h.len()).sum::<usize>()).unwrap_or(u32::MAX);
    let mut out: Vec<SessionMatch<'a>> =
        sessions.iter().filter_map(|s| one(s, facts, &wanted, total)).collect();
    out.sort_by_key(|m| {
        (m.confidence, std::cmp::Reverse(m.matched), std::cmp::Reverse(m.session.end))
    });
    out.truncate(MAX_LINKS);
    out
}

fn one<'a>(
    session: &'a Session,
    facts: &CommitFacts,
    wanted: &HashMap<&str, &[u64]>,
    total: u32,
) -> Option<SessionMatch<'a>> {
    let latest = facts.time.saturating_add(SLACK_SECS);
    let earliest = facts.parent_time.unwrap_or(0);
    let mut have: HashSet<(String, u64)> = HashSet::new();
    let mut in_window = false;
    for e in session.edits.iter().filter(|e| e.ts == 0 || e.ts <= latest) {
        let Some(rel) = facts.relative(&e.path, wanted) else {
            continue;
        };
        in_window |= e.ts >= earliest;
        have.extend(e.hashes.iter().map(|h| (rel.clone(), *h)));
    }
    let matched = wanted
        .iter()
        .map(|(path, hashes)| {
            hashes.iter().filter(|h| have.contains(&((*path).to_owned(), **h))).count()
        })
        .sum::<usize>();
    let matched = u32::try_from(matched).unwrap_or(u32::MAX);
    let confidence =
        grade(matched, total).or_else(|| in_window.then_some(SessionConfidence::TimeOnly))?;
    Some(SessionMatch { session, confidence, matched, total })
}

/// `exact` or `partial` from the share of the commit's lines found, `None` when too few are.
fn grade(matched: u32, total: u32) -> Option<SessionConfidence> {
    if matched >= EXACT_MIN_LINES && matched * 100 >= total.saturating_mul(EXACT_PERCENT) {
        return Some(SessionConfidence::Exact);
    }
    let share = matched > 0 && matched.saturating_mul(100) >= total.saturating_mul(PARTIAL_PERCENT);
    (share || matched >= PARTIAL_MIN_LINES).then_some(SessionConfidence::Partial)
}

#[cfg(test)]
mod tests;
