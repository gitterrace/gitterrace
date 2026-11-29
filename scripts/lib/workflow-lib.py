#!/usr/bin/env python3
"""Readers for the workflow files and the Makefile, shared by the lint and verify scripts.
Imported with importlib (the file name has a dash), never run."""

from __future__ import annotations

import re


def jobs(text: str) -> dict[str, str]:
    """Each job under `jobs:` (2-space job keys) with its body text."""
    out: dict[str, str] = {}
    cur = None
    inside = False
    for line in text.splitlines():
        if re.match(r"^jobs:\s*$", line):
            inside = True
            continue
        if inside and re.match(r"^\S", line):
            inside = False
        if not inside:
            continue
        m = re.match(r"^  ([A-Za-z0-9_-]+):\s*$", line)
        if m:
            cur = m.group(1)
            out[cur] = ""
        elif cur:
            out[cur] += line + "\n"
    return out


def recipe(makefile: str, target: str) -> str:
    """The tab-indented recipe lines of `target:`, backslash continuations joined."""
    text = makefile.replace("\\\n", " ")
    m = re.search(rf"^{re.escape(target)}:[^\n]*\n((?:\t[^\n]*\n)*)", text, re.M)
    return m.group(1) if m else ""
