#!/usr/bin/env python3
"""What a bench run measured, for release-gate's bench-match-check. Imported, not run.

A release binary's --version is the plain `v0.2.3`, with no commit, so the stamp cannot say what
was built. The run records it itself: the binary's sha256, and the HEAD of the checkout the
harness runs from with whether that checkout is dirty. The binary is built from that checkout,
so bench-match-check can require all three of the build it is about to ship.
"""

from __future__ import annotations

import hashlib
import importlib
import sys
from pathlib import Path
from typing import Any

bl = importlib.import_module("bench-lib")

Json = dict[str, Any]


def source(binary: str | Path, repo: str | Path = bl.ROOT) -> Json:
    """The fields to merge into a run's machine record."""
    status = bl.run(["git", "status", "--porcelain", "--untracked-files=no"], cwd=repo)
    return {
        "binary_sha256": hashlib.sha256(Path(binary).read_bytes()).hexdigest(),
        "source_commit": bl.run(["git", "rev-parse", "HEAD"], cwd=repo).strip(),
        "source_dirty": status.strip() != "",
    }


def self_test() -> None:
    import subprocess
    import tempfile

    def fail(msg: str) -> None:
        sys.exit(f"bench-source self-test failed: {msg}")

    with tempfile.TemporaryDirectory() as d:
        g = ["git", "-C", d, "-c", "user.name=t", "-c", "user.email=t@t"]
        subprocess.run([*g, "init", "-q"], check=True)
        Path(d, "f").write_text("a")
        subprocess.run([*g, "add", "f"], check=True)
        subprocess.run([*g, "commit", "-qm", "a"], check=True)
        head = bl.run(["git", "rev-parse", "HEAD"], cwd=d).strip()
        want = {"binary_sha256": hashlib.sha256(b"a").hexdigest(), "source_commit": head}
        if source(Path(d, "f"), d) != {**want, "source_dirty": False}:
            fail(f"a clean checkout read {source(Path(d, 'f'), d)}")
        Path(d, "f").write_text("b")
        if source(Path(d, "f"), d)["source_dirty"] is not True:
            fail("a dirty checkout read clean")


if __name__ == "__main__":
    self_test()
    print("bench-source self-test: ok")
