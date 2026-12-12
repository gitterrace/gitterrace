#!/usr/bin/env python3
"""CONV-NO-PAGER: a kit shell tool that runs git sets the pager guard first, and pages nothing.

A git command whose output goes to a terminal opens less. Under tmux nobody sees it wait, and a
gate slot is lost until someone presses q. A shell tool under `tools/` of the kit (source, dist
or a product's vendored kit copy) that has a non-comment line running `git` must also have a
non-comment line `export GIT_PAGER=cat` (the guard, usually with PAGER=cat). A sourced library is
held to the same rule: it can run first in a test. The guard is not enough alone: a `pager.<cmd>`
git setting overrides GIT_PAGER. So a git call that can page (diff, log, show, blame, grep, tag,
branch, stash, reflog, shortlog) also says `--no-pager` before the subcommand, in a kit tool and in
a kit hook (`hooks/*.sh` and the extensionless hooks), whether git is written out or held in a
variable (`$GIT`, "${git}"). Python tools run git with captured output, which
git never pages, and inherit the guard from the shell that starts them. Tests are exempt.

  no-pager.py [--repo DIR]
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

sys.dont_write_bytecode = True  # the copy in a product stays equal to its manifest
sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))
import config  # noqa: E402

RULE = "CONV-NO-PAGER"
TOOL = re.compile(r"(^|/)(kit|source|dist)/tools/[^/]+\.sh$")
HOOK = re.compile(r"(^|/)(kit|source|dist)/hooks/[^/.]+(\.sh)?$")
TEST = re.compile(r"_test\.sh$|(^|/)red-cases/")
RUNS_GIT = re.compile(r"(^|[\s;&|(`{])git\s")
# git as a command word: the name, or a variable that holds it ($GIT, "${git}", $GIT_BIN).
GIT_WORD = r'(?:git|"?\$\{?\w*(?:git|GIT)\w*\}?"?)'
# git, its global options (-C dir, -c k=v, --no-pager ...), then the subcommand.
CALL = re.compile(r"(?:^|[\s;&|(`{!'\"])" + GIT_WORD + r"((?:\s+(?:-[Cc]\s+\S+|--[\w-]+(?:=\S+)?|-[pP]))*)\s+([a-z][\w-]*)")
PAGING = {"diff", "log", "show", "blame", "grep", "tag", "branch", "stash", "reflog", "shortlog", "whatchanged", "annotate"}
TEXT_LINE = re.compile(r"^\s*(printf|echo|die|warn|fail|usage)\b")
GUARD = re.compile(r"^\s*export\s+GIT_PAGER=cat(\s|$)")


def problems(rel: str, text: str) -> list[str]:
    lines = [(n, ln) for n, ln in enumerate(text.splitlines(), 1) if not ln.lstrip().startswith("#")]
    if any(GUARD.match(ln) for _, ln in lines):
        return []
    hit = next((n for n, ln in lines if RUNS_GIT.search(ln)), None)
    return [] if hit is None else [f"{rel}:{hit}: runs git with no `export GIT_PAGER=cat` guard"]


def paging(rel: str, text: str) -> list[str]:
    """A call to a paging git subcommand without --no-pager before it."""
    out = []
    for n, ln in enumerate(text.splitlines(), 1):
        if ln.lstrip().startswith("#") or TEXT_LINE.match(ln):
            continue
        for m in CALL.finditer(ln):
            if m.group(2) in PAGING and "--no-pager" not in m.group(1).split():
                out.append(f"{rel}:{n}: git {m.group(2)} can open a pager: write `git --no-pager {m.group(2)}`")
    return out


def self_test() -> bool:
    red = "#!/bin/sh\nset -eu\ngit diff a b\n"
    guarded = "#!/bin/sh\nexport GIT_PAGER=cat PAGER=cat\ngit diff a b\n"
    comment_only = "#!/bin/sh\n# git diff is not run here\necho hi\n"
    guard_in_comment = "#!/bin/sh\n# export GIT_PAGER=cat\ngit log\n"
    no_git = "#!/bin/sh\necho digit x\n"
    nopager_red = ["git diff a b", 'x=$(git -C "$d" log -1)', '"$GIT" show HEAD', "sh -c 'git show {}'", "$git grep -l x"]
    nopager_ok = ["git --no-pager diff a b", 'git -C "$d" --no-pager log -1', "git show-ref -q x", "git rev-parse HEAD",
                  "printf 'git log failed'", "# git diff", "x=$(command -v git)", "git status --short"]
    ok = (
        all(paging("a.sh", ln) for ln in nopager_red) and not any(paging("a.sh", ln) for ln in nopager_ok)
        and bool(problems("a.sh", red)) and bool(problems("a.sh", guard_in_comment))
        and not problems("a.sh", guarded) and not problems("a.sh", comment_only)
        and not problems("a.sh", no_git)
    )
    if not ok:
        print(f"FAIL [{RULE}] self-test: an unguarded git call must fail and a guarded or commented one pass",
              file=sys.stderr)
    return ok


def scan(root: Path, cfg: dict, _rest: list[str]) -> int:
    bad, seen = [], 0
    rels = [r for r in config.tracked(root, cfg["scope"]["exclude"])
            if (TOOL.search(r) or HOOK.search(r)) and not TEST.search(r) and (root / r).is_file()]
    for rel, text in config.texts(root, rels, "replace"):
        seen += 1
        if TOOL.search(rel):
            bad += problems(rel, text)
        bad += paging(rel, text)
    return config.report(RULE, bad, f"{len(bad)} kit shell file(s) run git without the pager guard or --no-pager",
                         f"every git-running kit shell tool sets the pager guard and no paging git call lacks --no-pager ({seen} files)",
                         "Add `export GIT_PAGER=cat PAGER=cat` after the set line, and `--no-pager` after `git` on a paging call.")


if __name__ == "__main__":
    sys.exit(config.run(sys.argv[1:], self_test, scan))
