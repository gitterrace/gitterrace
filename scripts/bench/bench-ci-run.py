#!/usr/bin/env python3
"""Bench the binary the release run built, not a local build.

The release numbers must come from the binary users get. release-check.yml builds and
smoke-tests it on the macOS runner and keeps it as the `measured-macOS` artifact of the tag's
release run (scripts/verify/release-identity-check.py --ci compares the published binary with
that same file). This downloads it, checks it, and runs the bench harness on it:

  python3 scripts/bench/bench-ci-run.py vX.Y.Z [bench-run.py options]   fetch, check, bench
  python3 scripts/bench/bench-ci-run.py vX.Y.Z --fetch-only             fetch and check only
  python3 scripts/bench/bench-ci-run.py --self-test

Run it on macOS from a checkout of the tag: bench-run.py records the checkout's HEAD as the
build's source, and release-gate's bench-match-check requires it to be the commit it ships. Both
are checked here before anything is timed. It needs `gh` signed in, and exists for a release:
the tag's run only exists once the tag is pushed, so the real run happens then.
"""

from __future__ import annotations

import importlib.util
import os
import re
import subprocess
import sys
import tempfile
from collections.abc import Callable
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TAG = re.compile(r"^v\d+\.\d+\.\d+$")
Run = Callable[..., subprocess.CompletedProcess[str]]


def identity() -> object:
    """scripts/verify/release-identity-check.py, whose ci_binary finds the tag's artifact."""
    spec = importlib.util.spec_from_file_location(
        "release_identity", ROOT / "scripts/verify/release-identity-check.py"
    )
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def sh(cmd: list[str], cwd: Path = ROOT) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, capture_output=True, text=True, check=False, cwd=cwd)


def fetch(tag: str, into: Path, run: Run = sh, ci: Callable[..., Path] | None = None) -> Path:
    """The tag's measured binary in `into`, made executable and checked against the tag."""
    if not TAG.match(tag):
        sys.exit(f"bench-ci-run: {tag!r} is not a release tag like v1.2.3")
    find = ci or identity().ci_binary  # type: ignore[attr-defined]
    binary = find(tag, into, run)
    binary.chmod(0o755)  # an uploaded artifact does not keep the executable bit
    v = run([str(binary), "--version"])
    if v.returncode != 0 or not re.search(rf"(?<![\w.]){re.escape(tag)}(?![\w.])", v.stdout):
        sys.exit(f"bench-ci-run: {binary} says {v.stdout.strip()!r}, not {tag}")
    head = run(["git", "rev-parse", "HEAD"]).stdout.strip()
    want = run(["git", "rev-parse", f"{tag}^{{commit}}"]).stdout.strip()
    if not want or head != want:
        sys.exit(f"bench-ci-run: check out {tag} first, HEAD is {head[:12]} not {want[:12]}")
    return binary


def main(argv: list[str]) -> int:
    if argv[:1] == ["--self-test"]:
        return self_test()
    if not argv or argv[0].startswith("-"):
        sys.exit(__doc__)
    if sys.platform != "darwin":
        sys.exit("bench-ci-run: the measured artifact is a macOS binary, run this on macOS")
    tag, rest = argv[0], argv[1:]
    with tempfile.TemporaryDirectory() as d:
        binary = fetch(tag, Path(d))
        print(f"bench-ci-run: {tag} measured binary at {binary}")
        if rest == ["--fetch-only"]:
            return 0
        # bench-run.py reads the binary while it runs, so the temp dir stays until it ends.
        cmd = [sys.executable, str(ROOT / "scripts/bench/bench-run.py"), "--bin", str(binary)]
        return subprocess.run([*cmd, *rest], check=False, env=os.environ).returncode


def self_test() -> int:
    """The tag check, the executable bit, the version check and the checkout check."""

    def dies(why: str, f: Callable[[], object]) -> None:
        try:
            f()
        except SystemExit as e:
            if why not in str(e):
                sys.exit(f"bench-ci-run self-test failed: {why!r} not in {e}")
            return
        sys.exit(f"bench-ci-run self-test failed: no refusal for {why}")

    with tempfile.TemporaryDirectory() as t:
        d = Path(t)
        shipped = {"v": "git-terrace v1.2.3\n", "head": "abc\n", "tag": "abc\n"}

        def run(cmd: list[str], **_: object) -> subprocess.CompletedProcess[str]:
            if cmd[-1] == "--version":
                return subprocess.CompletedProcess(cmd, 0, shipped["v"], "")
            if cmd[-1] == "HEAD":
                return subprocess.CompletedProcess(cmd, 0, shipped["head"], "")
            return subprocess.CompletedProcess(cmd, 0, shipped["tag"], "")

        def ci(tag: str, into: Path, _run: Run) -> Path:
            (into / "git-terrace").write_bytes(b"x")
            (into / "git-terrace").chmod(0o644)
            return into / "git-terrace"

        def missing(tag: str, into: Path, _run: Run) -> Path:
            sys.exit("release-identity: no successful release run for " + tag)

        dies("not a release tag", lambda: fetch("main", d, run, ci))
        dies("not a release tag", lambda: fetch("v1.2", d, run, ci))
        dies("no successful release run", lambda: fetch("v1.2.3", d, run, missing))
        got = fetch("v1.2.3", d, run, ci)
        if not os.access(got, os.X_OK):
            sys.exit("bench-ci-run self-test failed: the artifact is not made executable")
        shipped["v"] = "git-terrace v1.2.2\n"
        dies("not v1.2.3", lambda: fetch("v1.2.3", d, run, ci))
        shipped["v"] = "git-terrace v1.2.30\n"
        dies("not v1.2.3", lambda: fetch("v1.2.3", d, run, ci))
        shipped["v"] = "git-terrace v1.2.3\n"
        shipped["head"] = "def\n"
        dies("check out v1.2.3 first", lambda: fetch("v1.2.3", d, run, ci))
    print("bench-ci-run self-test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
