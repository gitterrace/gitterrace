"""Which commits keep a benchmark record valid for HEAD.

A record names the commit it measured. It still stands for HEAD when every path changed since
then is inert: the bench times the server and the index, so a change that cannot alter the
binary's work or the numbers (docs, scripts, tests, the browser-side static files) does not
call for a 35 minute re-run. Any Rust outside tests, a manifest, a lockfile or a template does
(templates are compiled in and rendered by the pages the bench times). The bench never loads
static/ assets and measures no page paint, so static/ is inert. xtask/ is the build helper and
is not part of the shipped binary, so it is inert too (its manifest still is not).

Stdlib only. bench-regress-lib.py and scripts/lint/bench-inert-check.py use it.
"""

from __future__ import annotations

import fnmatch
import subprocess
from pathlib import Path

# The one table. A path is inert when it matches a pattern here and no NEVER pattern.
INERT = (
    "*/static/*",
    "static/*",
    "*/tests/*",
    "tests/*",
    "*/tests.rs",
    "scripts/*",
    "xtask/*",
    "docs/*",
    "*.md",
    ".github/*",
    "Makefile",
)
# Wins over INERT: what builds or configures the binary, whatever directory it sits in.
NEVER = (
    "*Cargo.toml",
    "*Cargo.lock",
    "*/build.rs",
    "build.rs",
    "rust-toolchain*",
    "*/templates/*",
    "templates/*",
)


def is_inert(path: str) -> bool:
    if any(fnmatch.fnmatchcase(path, p) for p in NEVER):
        return False
    return any(fnmatch.fnmatchcase(path, p) for p in INERT)


def inert_since(record: str, head: str, root: str | Path = ".") -> tuple[bool, list[str]]:
    """(valid, offending paths). Not valid, with the reason as the one entry, when the record's
    commit is not an ancestor of head."""

    def git(*a: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(["git", *a], cwd=root, capture_output=True, text=True)

    if git("merge-base", "--is-ancestor", record, head).returncode != 0:
        return False, [f"{record} is not an ancestor of {head}"]
    out = git("diff", "--name-only", f"{record}..{head}")
    if out.returncode != 0:
        return False, [f"git diff {record}..{head} failed"]
    bad = [p for p in out.stdout.splitlines() if not is_inert(p)]
    return not bad, bad
