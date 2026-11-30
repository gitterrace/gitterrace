#!/usr/bin/env python3
"""The corpus pin rule for the benchmark harness: every repo is measured at one fixed commit.
Imported, not run."""

from __future__ import annotations

import re
import sys
from typing import Any

Json = dict[str, Any]

PIN_SHA = re.compile(r"[0-9a-f]{40}")
PIN_TAG = re.compile(r"v\d+\.\d+\.\d+")


def pin_errors(repo: Json) -> list[str]:
    """Every corpus repo is measured at one fixed commit: a 40-hex `sha`, or for `local` (this
    repository) a release `tag`, since a sha of its own may not sit in the tree. A branch,
    HEAD or no pin at all moves under the bench, and two binaries then measure two inputs."""
    name = repo.get("name")
    if repo.get("local"):
        if "sha" in repo:
            return [f"{name}: local, so pin a release tag, never a sha of this repository"]
        if not PIN_TAG.fullmatch(str(repo.get("tag", ""))):
            return [f'{name}: local needs tag = "vX.Y.Z", a fixed release, not {repo.get("tag")!r}']
        return []
    if "tag" in repo or not PIN_SHA.fullmatch(str(repo.get("sha", ""))):
        return [f"{name}: needs sha = the 40-hex commit it is measured at"]
    return []


def pin_test() -> None:
    """Each moving or missing pin is refused, each fixed one passes."""
    bad = [
        {"name": "a", "local": "."},
        {"name": "b", "local": ".", "tag": "HEAD"},
        {"name": "c", "local": ".", "tag": "main"},
        {"name": "d", "local": ".", "sha": "0" * 40, "tag": "v1.0.0"},
        {"name": "e", "url": "u"},
        {"name": "f", "url": "u", "sha": "main"},
        {"name": "g", "url": "u", "sha": "0" * 40, "tag": "v1.0.0"},
    ]
    good = [{"name": "h", "local": ".", "tag": "v0.2.2"}, {"name": "i", "sha": "0" * 40}]
    passed = [r["name"] for r in bad if not pin_errors(r)]
    refused = [r["name"] for r in good if pin_errors(r)]
    if passed or refused:
        sys.exit(f"pin self-test failed: passed {passed}, refused {refused}")
