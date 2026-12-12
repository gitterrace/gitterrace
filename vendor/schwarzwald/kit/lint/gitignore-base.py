#!/usr/bin/env python3
"""CONV-GITIGNORE-BASE: the product's .gitignore carries every line of the shared base.

The base (lint/gitignore-base.txt) names what no product tracks: Finder litter, a session's
`.scratch-*` notes, lane clones, run output and tool caches. Each non-comment base line must stand,
as written, in the product's .gitignore; lint.toml [root] gitignore_exempt drops a line the
product cannot carry, or keeps a tracked file the base would hide. An entry reads
`LINE -- reason`; one with no reason fails. The product's own lines stay its own. The failure prints the merge: the
missing lines, ready to append.

  gitignore-base.py [--repo DIR]
"""

from __future__ import annotations

import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True  # the copy in a product stays equal to its manifest
sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))
import config  # noqa: E402

RULE = "CONV-GITIGNORE-BASE"
# The synced kit copy carries its own red-case fixtures, some named like the litter the base hides:
# the lint does not police the kit's files.
KIT_COPY = re.compile(r"^(vendor/)?schwarzwald/kit/")
BASE = Path(__file__).resolve().parent / "gitignore-base.txt"


def lines(text: str) -> list[str]:
    """The pattern lines of a gitignore: stripped, no comments or blanks."""
    return [s for s in (ln.strip() for ln in text.splitlines()) if s and not s.startswith("#")]


def split_exempt(entries: list[str]) -> tuple[list[str], list[str]]:
    """(exempt lines, entries with no reason): an entry is `LINE -- reason`."""
    found, bare = [], []
    for e in entries:
        line, sep, why = str(e).partition(" -- ")
        found.append(line.strip())
        if not sep or not why.strip():
            bare.append(str(e))
    return found, bare


def missing(base: list[str], have: list[str], exempt: list[str]) -> list[str]:
    return [b for b in base if b not in have and b not in exempt]


def tracked_ignored(root: Path, base: list[str]) -> list[str]:
    """Tracked files the base alone would ignore: the base must hide nothing a product keeps.

    The base is the only ignore file in a scratch repository, so a product's own rules never
    count. `git check-ignore --no-index` reports a path the base names even when it is tracked."""
    listed = subprocess.run(["git", "-C", str(root), "ls-files", "-z"], capture_output=True, check=True).stdout
    tracked = b"\0".join(p for p in listed.split(b"\0") if p and not KIT_COPY.match(p.decode("utf-8", "replace")))
    if not tracked:
        return []
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(["git", "-C", tmp, "init", "-q"], check=True)
        (Path(tmp) / ".gitignore").write_text("\n".join(base) + "\n", encoding="utf-8")
        out = subprocess.run(["git", "-C", tmp, "check-ignore", "--no-index", "-z", "--stdin"],
                             input=tracked, capture_output=True).stdout
    return [p for p in out.decode("utf-8", "replace").split("\0") if p]


def self_test() -> bool:
    return (lines("# c\n\n a \nb\n") == ["a", "b"] and missing(["a", "b", "c"], ["a"], ["c"]) == ["b"]
            and split_exempt(["x -- why", "y"]) == (["x", "y"], ["y"]))


def main(argv: list[str]) -> int:
    root, _ = config.take_repo(argv)
    cfg = config.load(root)
    if not self_test():
        print(f"FAIL [{RULE}] self-test")
        return 2
    path = root / ".gitignore"
    have = lines(path.read_text(encoding="utf-8")) if path.exists() else []
    base = lines(BASE.read_text(encoding="utf-8"))
    exempt, bare = split_exempt(cfg["root"]["gitignore_exempt"])
    if bare:
        print(f"FAIL [{RULE}] {len(bare)} gitignore_exempt entr{'y has' if len(bare) == 1 else 'ies have'} no reason")
        for b in bare:
            print(f"  {b}")
        print('  Write each as "LINE -- reason" in lint.toml [root] gitignore_exempt.')
        return 1
    gone = missing(base, have, exempt)
    if gone:
        print(f"FAIL [{RULE}] .gitignore lacks {len(gone)} base line{'' if len(gone) == 1 else 's'}")
        for g in gone:
            print(f"  {g}")
        print('  Append them to .gitignore, or list one in lint.toml [root] gitignore_exempt as "LINE -- reason".')
        return 1
    hidden = tracked_ignored(root, [b for b in base if b not in exempt])
    if hidden:
        print(f"FAIL [{RULE}] the base ignores {len(hidden)} tracked file{'' if len(hidden) == 1 else 's'}")
        for h in hidden[:20]:
            print(f"  {h}")
        print("  Untrack the file, or exempt it in lint.toml [root] gitignore_exempt as \"LINE -- reason\".")
        return 1
    print(f"PASS [{RULE}] .gitignore carries the shared base")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
