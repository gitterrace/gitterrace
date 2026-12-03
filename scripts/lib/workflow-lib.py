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


def steps(body: str) -> list[dict[str, str]]:
    """The steps of a job body (or of a composite action's `runs:`) as their top-level keys.

    A value is its text: an inline scalar as is, a block scalar (`run: |`) as its lines with the
    indent of the first removed, a nested map (`with:`) as its raw lines. A step starts at a
    `- ` item under `steps:`; its keys sit two columns right of the dash.
    """
    out: list[dict[str, str]] = []
    lines = body.splitlines()
    i, dash = 0, None
    while i < len(lines) and dash is None:
        if m := re.match(r"^(\s*)steps:\s*$", lines[i]):
            dash = len(m.group(1)) + 2
        i += 1
    if dash is None:
        return out
    cur: dict[str, str] | None = None
    key = ""
    block: list[str] = []

    def close() -> None:
        if cur is not None and key and block:
            pad = min(len(x) - len(x.lstrip()) for x in block if x.strip())
            cur[key] = "\n".join(x[pad:] for x in block).strip("\n")

    for line in lines[i:]:
        if line.strip() and len(line) - len(line.lstrip()) < dash:
            break
        if m := re.match(rf"^ {{{dash}}}- ?(.*)$", line):
            close()
            cur, key, block = {}, "", []
            out.append(cur)
            line = " " * (dash + 2) + m.group(1)
        if cur is None:
            continue
        if m := re.match(rf"^ {{{dash + 2}}}([A-Za-z0-9_-]+):\s?(.*)$", line):
            close()
            key, value, block = m.group(1), m.group(2).strip(), []
            cur[key] = "" if value in ("|", ">", "|-", ">-") else value.strip("'\"")
            if cur[key]:
                key = ""
        elif key:
            block.append(line)
    close()
    return out
