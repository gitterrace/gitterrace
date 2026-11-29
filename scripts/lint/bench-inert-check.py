#!/usr/bin/env python3
"""Prove the inert-path rule that keeps a benchmark record valid for HEAD refuses what it must.

python3 scripts/lint/bench-inert-check.py --self-test   throwaway repo, green and red diffs
"""

from __future__ import annotations

import importlib
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bench"))
bi = importlib.import_module("bench-inert-lib")


def fx(top: str, rest: str) -> str:
    """A made-up fixture path. Built from its parts so names-check R7, which resolves every
    literal repo path in a script, does not read the throwaway repo's files as stale ones."""
    return f"{top}/{rest}"


def self_test() -> int:
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)

        def git(*a: str) -> str:
            r = subprocess.run(
                ["git", "-c", "user.name=t", "-c", "user.email=t@t", *a],
                cwd=root,
                capture_output=True,
                text=True,
                check=True,
            )
            return r.stdout.strip()

        def commit(*files: str) -> str:
            for f in files:
                p = root / f
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text(p.read_text() + "x\n" if p.exists() else "x\n")
            git("add", "-A")
            git("commit", "-qm", "c")
            return git("rev-parse", "HEAD")

        git("init", "-q", "-b", "main")
        base = commit("README.md")
        bad: list[str] = []

        def case(label: str, files: list[str], want: bool, named: str = "") -> None:
            git("checkout", "-q", "-B", "t", base)
            head = commit(*files)
            ok, paths = bi.inert_since(base, head, root)
            if ok != want or (named and named not in " ".join(paths)):
                bad.append(f"{label}: got {ok} {paths}")

        case("static only", [fx("crates", "x/static/app.js")], True)
        case("tests dir only", [fx("crates", "x/tests/a.rs")], True)
        case("scripts only", [fx("scripts", "x.mjs")], True)
        case("xtask only", ["xtask/src/theme.rs"], True)
        case("xtask manifest refused", ["xtask/Cargo.toml"], False, "xtask/Cargo.toml")
        src = fx("crates", "x/src/lib.rs")
        case("src refused", [src], False, src)
        case("lockfile refused", ["Cargo.lock"], False, "Cargo.lock")
        case("template refused", [fx("crates", "x/templates/a.html")], False, "a.html")
        case(
            "static plus src names the src",
            [fx("crates", "x/static/app.js"), "src/main.rs"],
            False,
            "src/main.rs",
        )
        git("checkout", "-q", "-B", "other", base)
        side = commit(fx("scripts", "y.sh"))
        git("checkout", "-q", "-B", "t", base)
        head = commit(fx("scripts", "z.sh"))
        ok, _ = bi.inert_since(side, head, root)
        if ok:
            bad.append("a record that is not an ancestor of HEAD was kept")
    for b in bad:
        print("bench-inert-check self-test FAILED:", b)
    if not bad:
        print("bench-inert-check self-test ok")
    return 1 if bad else 0


if __name__ == "__main__":
    if "--self-test" not in sys.argv[1:]:
        sys.exit("usage: bench-inert-check.py --self-test")
    sys.exit(self_test())
