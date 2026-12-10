#!/usr/bin/env python3
"""Prove the tip of a clone compiles, once, and leave a record commits-check reads.

A lane that writes Rust may not run `make` or a workspace test, yet a delivery that never
compiled costs a full round trip when land-check finds out. This is the one cheap proof that
fits both limits: a `cargo check --all-targets --locked` (no codegen, no test run) then
`cargo clippy --workspace --all-targets --locked -- -D warnings`, so a lint red is found
before the gate does, against the committed tip, serialized behind the machine-wide build
lock so concurrent lanes queue instead of fighting over cargo's own lock.

  python3 scripts/dev/proof-run.py             check HEAD, write .git/compile-proof/<sha>
  python3 scripts/dev/proof-run.py --has <rev>   exit 0 when <rev> has a record, else 1
  python3 scripts/dev/proof-run.py --has-clippy <rev>   same, and the record includes clippy
  python3 scripts/dev/proof-run.py --self-test

The tree must be clean: a record names a commit, so it may only vouch for what is committed.
Commit first, prove, then hand over; an amend or a new commit needs a new proof. All clones
under <repo>/.wt share one target, <repo>/.wt/.proof-target (CARGO_TARGET_DIR overrides it),
and its .build.lock is the lock. The record lives in the clone's git dir, so it is never
tracked and never travels with a push.
TEST_PROOF_CMD and TEST_PROOF_CLIPPY_CMD replace the cargo commands in the self-test only.
"""

from __future__ import annotations

import fcntl
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

CHECK = ["cargo", "check", "--all-targets", "--locked"]
CLIPPY = ["cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"]


def git(cwd: Path, *args: str) -> tuple[int, str]:
    p = subprocess.run(
        ["git", "-C", str(cwd), *args], capture_output=True, encoding="utf-8", check=False
    )
    return p.returncode, p.stdout.strip()


def record_dir(cwd: Path) -> Path:
    _, common = git(cwd, "rev-parse", "--path-format=absolute", "--git-common-dir")
    return Path(common) / "compile-proof"


def has_proof(cwd: Path, rev: str, clippy: bool = False) -> bool:
    """A record is line 1 sha, line 2 check command, then optional `clippy: <cmd>` and a stamp.
    Records from before clippy was added have no clippy line: still valid as a compile proof,
    never as a clippy one, so a clippy lookup sends the lane to run proof-run again."""
    code, sha = git(cwd, "rev-parse", "--verify", "-q", f"{rev}^{{commit}}")
    rec = record_dir(cwd) / sha
    if code != 0 or not rec.is_file():
        return False
    if not clippy:
        return True
    return any(ln.startswith("clippy: ") for ln in rec.read_text(encoding="utf-8").splitlines())


def shared_target(cwd: Path) -> Path:
    if os.environ.get("CARGO_TARGET_DIR"):
        return Path(os.environ["CARGO_TARGET_DIR"])
    _, top = git(cwd, "rev-parse", "--show-toplevel")
    parent = Path(top).parent
    return parent / ".proof-target" if parent.name == ".wt" else Path(top) / "target"


def prove(cwd: Path) -> int:
    _, dirty = git(cwd, "status", "--porcelain", "--untracked-files=no")
    if dirty:
        print("proof-run: refused: the tree has uncommitted changes; commit first", file=sys.stderr)
        return 1
    code, sha = git(cwd, "rev-parse", "HEAD")
    if code:
        print("proof-run: refused: no commit at HEAD", file=sys.stderr)
        return 1
    if has_proof(cwd, sha, clippy=True):
        print(f"proof-run: {sha[:9]} already proven")
        return 0
    target = shared_target(cwd)
    target.mkdir(parents=True, exist_ok=True)
    cmd = os.environ.get("TEST_PROOF_CMD", "").split() or CHECK
    lint = os.environ.get("TEST_PROOF_CLIPPY_CMD", "").split() or CLIPPY
    env = {**os.environ, "CARGO_TARGET_DIR": str(target), "GITTERRACE_BUILD_LOCK": "1"}
    with open(target / ".build.lock", "w", encoding="utf-8") as lock:
        t0 = time.monotonic()
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            print("proof-run: waiting for the build lock (another lane is building)", flush=True)
            fcntl.flock(lock, fcntl.LOCK_EX)
        print(f"proof-run: {' '.join(cmd)} (waited {time.monotonic() - t0:.0f}s)", flush=True)
        rc = subprocess.run(cmd, cwd=cwd, env=env, check=False).returncode
        if rc:
            print(
                f"proof-run: FAIL, {sha[:9]} does not compile; fix, commit, run again",
                file=sys.stderr,
            )
            return rc
        print(f"proof-run: {' '.join(lint)}", flush=True)
        rc = subprocess.run(lint, cwd=cwd, env=env, check=False).returncode
    if rc:
        print(
            f"proof-run: FAIL, {sha[:9]} has clippy warnings; fix, commit, run again",
            file=sys.stderr,
        )
        return rc
    d = record_dir(cwd)
    d.mkdir(parents=True, exist_ok=True)
    stamp = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    (d / sha).write_text(
        f"{sha}\n{' '.join(cmd)}\nclippy: {' '.join(lint)}\n{stamp}\n", encoding="utf-8"
    )
    print(f"proof-run: PASS, recorded {d / sha}")
    return 0


def self_test() -> int:
    ok = True
    with tempfile.TemporaryDirectory() as d:
        root = Path(d, "r")
        root.mkdir()
        g = ["-c", "user.name=t", "-c", "user.email=t@t"]
        git(root, "init", "-q")
        (root / "a").write_text("1", encoding="utf-8")
        git(root, "add", "a")
        git(root, *g, "commit", "-qm", "one")
        os.environ["CARGO_TARGET_DIR"] = str(Path(d, "t"))
        os.environ["TEST_PROOF_CMD"] = "false"
        ok = ok and prove(root) != 0 and not has_proof(root, "HEAD")  # red: no record
        os.environ["TEST_PROOF_CMD"] = "true"
        os.environ["TEST_PROOF_CLIPPY_CMD"] = "false"
        ok = ok and prove(root) != 0 and not has_proof(root, "HEAD")  # red: clippy fails
        os.environ["TEST_PROOF_CLIPPY_CMD"] = "true"
        (root / "a").write_text("2", encoding="utf-8")
        ok = ok and prove(root) != 0 and not has_proof(root, "HEAD")  # red: dirty tree
        git(root, *g, "commit", "-qam", "two")
        ok = ok and prove(root) == 0 and has_proof(root, "HEAD", clippy=True)  # green
        old = record_dir(root) / git(root, "rev-parse", "HEAD")[1]
        old.write_text("sha\ncargo check\nstamp\n", encoding="utf-8")  # pre-clippy record
        ok = ok and has_proof(root, "HEAD") and not has_proof(root, "HEAD", clippy=True)  # red
        ok = ok and prove(root) == 0 and has_proof(root, "HEAD", clippy=True)  # migrated
        git(root, *g, "commit", "-q", "--allow-empty", "-m", "three")
        ok = ok and not has_proof(root, "HEAD") and has_proof(root, "HEAD~")  # new tip, new proof
        with open(Path(d, "t", ".build.lock"), "w", encoding="utf-8") as held:
            fcntl.flock(held, fcntl.LOCK_EX)
            with open(Path(d, "t", ".build.lock"), "w", encoding="utf-8") as probe:
                try:
                    fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    ok = False  # red: the lock must exclude a second holder
                except OSError:
                    pass
    print("proof-run self-test", "ok" if ok else "FAILED")
    return 0 if ok else 1


def main() -> int:
    args = sys.argv[1:]
    if args == ["--self-test"]:
        return self_test()
    if args[:1] == ["--has"] and len(args) == 2:
        return 0 if has_proof(Path.cwd(), args[1]) else 1
    if args[:1] == ["--has-clippy"] and len(args) == 2:
        return 0 if has_proof(Path.cwd(), args[1], clippy=True) else 1
    if args:
        print(__doc__, file=sys.stderr)
        return 2
    return prove(Path.cwd())


if __name__ == "__main__":
    sys.exit(main())
