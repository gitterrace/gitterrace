//! The fork link on a branch's log.

use crate::app::App;
use crate::pagehead::Action;

/// The "since it left the current branch" link of a branch's log: the compare page from the
/// commit the branch forked from the checked out branch at to its tip. That branch need not be
/// the repository's default branch. `None` for the checked out branch itself, for a rev that
/// is no local branch, and when the histories share nothing.
pub(super) fn since_left(a: &App, rev: &str, id: &str) -> Option<Action> {
    let current = a.repo.head_branch().filter(|c| c != rev)?;
    let is_branch = a
        .repo
        .refs()
        .ok()?
        .iter()
        .any(|r| r.kind == gitterrace_git::RefKind::Branch && r.name == rev);
    let base = a.repo.merge_base(&current, id).ok().flatten().filter(|_| is_branch)?;
    let href = crate::compare::compare_href(Some(&base), rev);
    (!href.is_empty()).then_some(Action { label: "Since it left the current branch", href })
}
