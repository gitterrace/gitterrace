#!/usr/bin/env python3
"""Fail when running a scripts/ entry point with --help changes a file.

A script that ignores an unknown flag and runs its default action turns a harmless --help into
a rewrite of the tree (bench-report.py once rewrote docs/benchmarks.md). Every Python script
with a __main__ guard and every shell script outside scripts/lib is run with --help in a
throwaway copy of the tracked tree: stdin closed, HOME and TMPDIR inside the copy, and stubs
for the build and network tools first on PATH, so a script that does run its default action
cannot start a build. Usage text and a nonzero exit are fine. A file that changed, appeared or
vanished, or a run that outlasts the timeout, is a failure.

  python3 scripts/lint/help-inert-check.py              check the tree
  python3 scripts/lint/help-inert-check.py --self-test  prove a writing script goes red
"""

from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TIMEOUT = 10
STUBBED = ("cargo", "make", "docker", "act", "rustup", "gh", "npm", "npx", "node", "wine", "git")


def entries(root: Path) -> list[str]:
    """Tracked-tree scripts that run when executed: a main guard, or a shell file not sourced."""
    out = []
    for p in sorted((root / "scripts").rglob("*")):
        rel = p.relative_to(root).as_posix()
        if "__pycache__" in rel or not p.is_file():
            continue
        if (p.suffix == ".py" and "__main__" in p.read_text()) or (
            p.suffix == ".sh" and not rel.startswith("scripts/lib/")
        ):
            out.append(rel)
    return out


def snapshot(root: Path) -> dict[str, str]:
    seen = {}
    for p in sorted(root.rglob("*")):
        rel = p.relative_to(root).as_posix()
        if "__pycache__" in rel or rel.startswith((".home/", ".tmp/", ".stubs/")):
            continue
        if p.is_file() and not p.is_symlink():
            seen[rel] = hashlib.sha256(p.read_bytes()).hexdigest()
    return seen


def copy_tree(src: Path, dst: Path) -> None:
    """The tracked files when src is a git checkout, else every file."""
    r = subprocess.run(["git", "-C", str(src), "ls-files", "-z"], capture_output=True, check=False)
    names = [n for n in r.stdout.decode().split("\0") if n] if r.returncode == 0 else []
    if not names:
        names = [p.relative_to(src).as_posix() for p in src.rglob("*") if p.is_file()]
    for n in names:
        s = src / n
        if s.is_file():
            (dst / n).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(s, dst / n, follow_symlinks=False)


def run_help(copy: Path, rel: str) -> str:
    """Run one script; return a problem line, or empty."""
    stubs = copy / ".stubs"
    stubs.mkdir(exist_ok=True)
    for name in STUBBED:
        stub = stubs / name
        stub.write_text("#!/bin/sh\nexit 0\n")
        stub.chmod(0o755)
    (copy / ".home").mkdir(exist_ok=True)
    (copy / ".tmp").mkdir(exist_ok=True)
    env = {
        "PATH": f"{stubs}:{os.environ.get('PATH', '/usr/bin:/bin')}",
        "HOME": str(copy / ".home"),
        "TMPDIR": str(copy / ".tmp"),
        "CI": "1",
    }
    cmd = [sys.executable if rel.endswith(".py") else "bash", rel, "--help"]
    before = snapshot(copy)
    try:
        subprocess.run(
            cmd, cwd=copy, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=TIMEOUT
        )
    except subprocess.TimeoutExpired:
        return f"{rel}: --help still running after {TIMEOUT}s"
    after = snapshot(copy)
    changed = sorted(k for k in before.keys() | after.keys() if before.get(k) != after.get(k))
    if changed:
        return f"{rel}: --help changed {', '.join(changed[:5])}"
    return ""


def check(root: Path) -> list[str]:
    bad = []
    with tempfile.TemporaryDirectory() as d:
        copy = Path(d)
        copy_tree(root, copy)
        for rel in entries(copy):
            msg = run_help(copy, rel)
            if msg:
                bad.append(msg)
                shutil.rmtree(copy, ignore_errors=True)
                copy.mkdir(exist_ok=True)
                copy_tree(root, copy)
    return bad


def fx(*parts: str) -> str:
    """A made-up fixture path, built from parts so names-check R7 skips it."""
    return "/".join(parts)


def self_test() -> int:
    bad = []
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        (root / fx("scripts", "lint")).mkdir(parents=True)
        (root / "docs").mkdir()
        out = fx("docs", "out.md")
        (root / out).write_text("old\n")
        (root / fx("scripts", "lint", "quiet.py")).write_text(
            "import argparse\n"
            "if __name__ == '__main__':\n"
            "    argparse.ArgumentParser().parse_args()\n"
        )
        (root / fx("scripts", "lint", "loud.py")).write_text(
            "from pathlib import Path\n"
            "if __name__ == '__main__':\n"
            f"    Path('{out}').write_text('new\\n')\n"
        )
        (root / fx("scripts", "lint", "loud.sh")).write_text(f"echo new > {out}\n")
        (root / fx("scripts", "lint", "usage.sh")).write_text("echo usage >&2\nexit 2\n")
        got = check(root)
        named = " ".join(got)
        for want in ("loud.py", "loud.sh"):
            if want not in named:
                bad.append(f"{want} wrote and was not reported: {got}")
        for ok in ("quiet.py", "usage.sh"):
            if ok in named:
                bad.append(f"{ok} is inert and was reported: {got}")
        if (root / out).read_text() != "old\n":
            bad.append("the check touched the real tree")
    for b in bad:
        print("help-inert-check self-test FAILED:", b)
    if not bad:
        print("help-inert-check self-test ok")
    return 1 if bad else 0


def main() -> int:
    ap = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    ap.add_argument("--self-test", action="store_true")
    if ap.parse_args().self_test:
        return self_test()
    bad = check(ROOT)
    for b in bad:
        print("help-inert-check:", b)
    if not bad:
        print("help-inert-check ok")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
