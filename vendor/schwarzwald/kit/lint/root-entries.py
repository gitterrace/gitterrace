#!/usr/bin/env python3
"""CONV-ROOT-ENTRIES: the repository root holds only what the product allows, and no strays.

Three checks on the top level, all from lint.toml [root]:

- the tracked top-level entries number at most `max` (the budget, 0 turns it off).

- every tracked top-level entry is on `allow` (a file or folder name). A new root file fails
  until it moves under a folder or joins the list, next to the reason it must sit at the root.
  An empty `allow` turns this check off.
- nothing untracked and unignored sits at the root or anywhere inside the folders on
  `scratch_free` (default `.agents`): a session's note, log, draft or new skill left there reads
  as part of the project to every later session. Scratch goes to an ignored folder, a real file
  is committed.

  root-entries.py [--repo DIR]
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.dont_write_bytecode = True  # the copy in a product stays equal to its manifest
sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))
import config  # noqa: E402

RULE = "CONV-ROOT-ENTRIES"


def not_allowed(names: list[str], allow: list[str]) -> list[str]:
    """Tracked top-level entries that are not on allow, once each."""
    tops = sorted({n.split("/", 1)[0] for n in names if n})
    return [t for t in tops if t not in allow]


def over_budget(names: list[str], limit: int) -> str:
    """A message when the tracked top-level entries outnumber a budget above 0, else empty."""
    count = len({n.split("/", 1)[0] for n in names if n})
    return f"{count} tracked root entries, budget {limit}" if limit and count > limit else ""


def strays(listing: list[str], scratch_free: list[str]) -> list[str]:
    """Untracked, unignored paths at the root, or anywhere inside a scratch-free folder."""
    out = []
    for p in listing:
        if p.rstrip("/").count("/") == 0 or any(
            p.startswith(d.rstrip("/") + "/") for d in scratch_free
        ):
            out.append(p)
    return out


def self_test() -> bool:
    ok = (
        over_budget(["a/x", "a/y"], 1) == ""
        and over_budget(["a", "b"], 1) != ""
        and not_allowed(["a/x", "a/y", "b", "README.md"], ["a", "README.md"]) == ["b"]
        and strays(
            ["note.md", "docs/x.md", ".agents/draft.md", ".agents/skills/new/"], [".agents"]
        )
        == ["note.md", ".agents/draft.md", ".agents/skills/new/"]
    )
    return config.self_check(RULE, ok, "a stray root entry must be found and an allowed one pass")


def scan(root: Path, cfg: dict, _rest: list[str]) -> int:
    allow, free = cfg["root"]["allow"], cfg["root"]["scratch_free"]
    tracked = config.git(root, "ls-files", "-z").split("\0")
    others = config.git(
        root, "ls-files", "--others", "--exclude-standard", "--directory", "--no-empty-directory"
    ).splitlines()
    over = over_budget(tracked, cfg["root"]["max"])
    loose = not_allowed(tracked, allow) if allow else []
    stray = strays(others, free)
    bad = [over] if over else []
    bad += [f"{b}: tracked at the root but not on lint.toml [root] allow" for b in loose]
    bad += [f"{b}: untracked and unignored at the root" for b in stray]
    return config.report(
        RULE,
        bad,
        f"{len(bad)} root problem{'' if len(bad) == 1 else 's'}",
        "the root holds only allowed and tracked entries",
        "Move an entry under a folder or retire one: the budget only goes down.",
        "Move a file under a folder, add a root file to [root] allow with its reason, commit a real",
        "new file, or ignore a tool's cache. Scratch goes to an ignored folder.",
    )


if __name__ == "__main__":
    sys.exit(config.run(sys.argv[1:], self_test, scan))
