//! Which local agent sessions produced a commit. Reads transcript files outside the repository,
//! so it is this machine's alone: a committed-only (public) handle refuses it, and nothing is
//! listed or opened unless `agents.enabled` put roots in force.

use std::path::PathBuf;

use gitterrace_agents::{Budget, Limits, find};
use gitterrace_index::{CommitFacts, SessionMatch, link_sessions};
use gitterrace_types::api::{CommitSessions, SessionLink};

use crate::bounds::checked;
use crate::core::ApiState;
use crate::error::ApiError;

/// The one agent whose transcripts are read today.
const AGENT: &str = "claude";

fn link(m: &SessionMatch<'_>) -> SessionLink {
    let s = m.session;
    SessionLink {
        agent: AGENT.to_owned(),
        branch: s.branch.clone(),
        commit_lines: m.total,
        confidence: m.confidence,
        cwd: s.cwd.clone(),
        end: s.end,
        first_prompt: s.first_prompt.clone(),
        id: s.id.clone(),
        matched_lines: m.matched,
        prompts: s.prompts,
        // Only a validated session id is ever kept, so this is a command and nothing else.
        resume: format!("{AGENT} --resume {}", s.id),
        start: s.start,
    }
}

impl ApiState {
    /// The folders a session of this repository may have run in: the working tree and every
    /// linked worktree. Never opened: they only name the transcript folders to look at.
    fn session_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = vec![self.repo.root()];
        if let Ok(list) = self.repo.linked_worktrees() {
            dirs.extend(list.into_iter().filter_map(|w| w.path).map(PathBuf::from));
        }
        dirs
    }

    /// The sessions that may have produced commit `id`, best first.
    pub fn commit_sessions(&self, id: &str) -> Result<CommitSessions, ApiError> {
        self.only_here("agent sessions")?;
        let Some(roots) = self.settings().agents else {
            return Err(ApiError::BadRequest(
                "agent sessions are off: set agents.enabled in config.toml".to_owned(),
            ));
        };
        let id = self.repo.resolve(checked(id)?)?;
        let detail = self.repo.commit(&id)?;
        let parent_time = match detail.summary.parents.first() {
            Some(p) => {
                self.repo.summaries(std::slice::from_ref(p))?.first().map(|s| s.committer.time)
            }
            None => None,
        };
        let dirs = self.session_dirs();
        let names: Vec<String> = dirs.iter().map(|d| d.to_string_lossy().into_owned()).collect();
        let facts = CommitFacts::from_detail(&detail, parent_time, &names);
        let found = find(&roots, &dirs, &Budget::default());
        let set = self.index.sessions_refresh(&found, &Limits::default());
        Ok(CommitSessions {
            commit: id,
            omitted_files: set.omitted,
            sessions: link_sessions(&set.sessions, &facts).iter().map(link).collect(),
        })
    }
}

#[cfg(test)]
mod tests;
