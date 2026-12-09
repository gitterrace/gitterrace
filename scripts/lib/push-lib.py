#!/usr/bin/env python3
"""The red-CI exception of scripts/release/push-check.py: which tests a pushed range claims fixed
and whether they are the ones a failed hosted run reports. Imported with importlib (the file name
has a dash) by push-check.py, never run."""

from __future__ import annotations

import json
import re
import subprocess
import tempfile
from collections.abc import Callable
from pathlib import Path

# Conclusions that are a pass, for a run and for a job.
GREEN = ("success", "skipped", "neutral")


def git(repo: Path, *args: str) -> tuple[int, str]:
    p = subprocess.run(["git", *args], cwd=repo, capture_output=True, text=True)
    return p.returncode, p.stdout.strip()


def never_started(repo: Path, run_id: object) -> bool:
    """Whether every job of the run that is not green was cancelled before any step started.

    A run's conclusion is `failure` as soon as one job is not green, also when GitHub cancelled
    that job for lack of a runner. Such a job tested nothing, so the run has no verdict. Anything
    unreadable (no job list, a job without a step list) keeps the run's own conclusion.
    """
    p = subprocess.run(
        ["gh", "run", "view", str(run_id), "--json", "jobs"],
        cwd=repo, capture_output=True, text=True, check=False,
    )  # fmt: skip
    try:
        jobs = json.loads(p.stdout)["jobs"] if p.returncode == 0 else None
    except (ValueError, KeyError, TypeError):
        jobs = None
    if not isinstance(jobs, list) or not all(isinstance(j, dict) for j in jobs):
        return False
    rest = [j for j in jobs if j.get("conclusion") not in GREEN]
    return bool(rest) and all(
        j.get("status") == "completed"
        and j.get("conclusion") == "cancelled"
        and j.get("steps") == []
        for j in rest
    )


def failed_tests(repo: Path, run_id: object) -> set[str]:
    """The names of the tests the failed jobs of a run report as FAILED, empty when unreadable."""
    p = subprocess.run(
        ["gh", "run", "view", str(run_id), "--log-failed"],
        cwd=repo, capture_output=True, text=True, check=False,
    )  # fmt: skip
    if p.returncode != 0:
        return set()
    return set(re.findall(r"\btest (\S+) \.\.\. FAILED", p.stdout))


def proven_tests(repo: Path, rng: str) -> set[str]:
    """Test names that a `Tests: a, b red-then-green` line of a commit in `rng` claims fixed."""
    rc, out = git(repo, "log", "--format=%B%x00", rng)
    names: set[str] = set()
    if rc != 0:
        return names
    for line in out.replace("\x00", "\n").splitlines():
        m = re.match(r"^Tests:\s*(.+?)\s+red[- ]then[- ]green\b", line, re.I)
        if m:
            names |= {n for n in re.split(r"[,\s]+", m.group(1)) if n}
    return names


def proves(tests: set[str], proof: set[str]) -> bool:
    """Whether every failed test is named by the proof, in full or by its last path segment."""
    return bool(tests) and all(t in proof or t.rsplit("::", 1)[-1] in proof for t in tests)


def run_proven(repo: Path, run_ids: list[str], proof: set[str]) -> bool:
    """Whether every failed run reports only tests that the proof names."""
    return all(proves(failed_tests(repo, i), proof) for i in run_ids)


def proof_self_test() -> list[str]:
    """proven_tests reads only `Tests: ... red-then-green` lines of the range."""
    fails: list[str] = []
    with tempfile.TemporaryDirectory() as tmp:
        repo = Path(tmp)
        git(repo, "init", "-q", "-b", "main", ".")
        for k, v in (("user.name", "t"), ("user.email", "t@t"), ("core.hooksPath", "/dev/null")):
            git(repo, "config", k, v)
        git(repo, "commit", "-q", "--allow-empty", "-m", "base")
        git(repo, "commit", "-q", "--allow-empty", "-m",
            "fix: x\n\nTests: a_test, b_test red-then-green")  # fmt: skip
        git(repo, "commit", "-q", "--allow-empty", "-m", "fix: y\n\nTests: c_test green")
        git(repo, "commit", "-q", "--allow-empty", "-m", "fix: z\n\nmentions d_test red-then-green")
        got = proven_tests(repo, "HEAD~3..HEAD")
        if got != {"a_test", "b_test"}:
            fails.append(f"Tests: lines read as {got}")
        if proven_tests(repo, "nope..HEAD"):
            fails.append("an unreadable range proved a test")
    return fails


def land_pass_self_test(
    repo: Path, problems: Callable[..., list[str]], record_dir: Callable[..., Path]
) -> list[str]:
    """Rule 6 on a fixture: a crates/ range needs a record for exactly its tip."""
    fails: list[str] = []
    branch = "refs/heads/work"
    base = git(repo, "rev-parse", "HEAD")[1]
    (repo / "crates").mkdir(exist_ok=True)
    (repo / "crates" / "lib.rs").write_text("fn x() {}\n")
    git(repo, "add", "crates")
    git(repo, "commit", "-qm", "rust")
    tip = git(repo, "rev-parse", "HEAD")[1]
    (repo / "docs.md").write_text("d\n")
    git(repo, "add", "docs.md")
    git(repo, "commit", "-qm", "docs only")
    doc_tip = git(repo, "rev-parse", "HEAD")[1]

    def run(name: str, want_red: bool, old: str, new: str, ref: str = branch) -> None:
        got = [b for b in problems(repo, "origin", [f"x {new} {ref} {old}"]) if "land-pass" in b]
        if bool(got) != want_red:
            fails.append(f"{name}: want {'red' if want_red else 'green'}, got {got}")

    run("crates range without a land-pass record", True, base, tip)
    run("crates range on a new branch without a record", True, "0" * 40, tip)
    rec = record_dir(repo, "land-pass")
    rec.mkdir(exist_ok=True)
    (rec / base).write_text("t\n")
    run("a record for another sha", True, base, tip)
    (rec / tip).write_text("t\n")
    run("crates range with a record for its tip", False, base, tip)
    # The record names the tip: a later commit on top of a passed one is not covered.
    run("a tip past the recorded one", True, base, doc_tip)
    run("a range touching no crates path", False, tip, doc_tip)
    # Same tree, new dates (land.sh --plan, a date rebase): covered. One byte more: not.
    tree = git(repo, "rev-parse", f"{tip}^{{tree}}")[1]
    (rec / tip).unlink()
    (rec / f"tree-{tree}").write_text("t\n")
    git(repo, "checkout", "-q", "--detach", base)
    git(repo, "read-tree", "--reset", "-u", tip)
    git(repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "rust redated")
    redated = git(repo, "rev-parse", "HEAD")[1]
    (repo / "crates" / "lib.rs").write_text("fn x() {}\n\n")
    git(repo, "commit", "-qam", "rust plus a byte")
    changed = git(repo, "rev-parse", "HEAD")[1]
    run("the same tree under a new sha", False, base, redated)
    run("a tree one byte different", True, base, changed)
    return fails
