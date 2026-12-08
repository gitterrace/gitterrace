#!/usr/bin/env python3
"""Fail when a browser check swallows a timed-out wait or asks one point which file it is in.

Two rules over scripts/**/*.mjs:
  - swallowed wait: a waitForFunction / waitForSelector / waitForURL / reloadUntil / poll / ready
    whose rejection is caught into nothing (.catch(() => {}), null, undefined, false). The check
    then reads a page that never got where it waited for, and passes or fails on a guess:
    live-read sampled no file at all, the lazy file it scrolled to was never loaded. Let the
    timeout throw, or turn it into a failure that names what did not happen.
  - one-point section: elementFromPoint(...).closest('section...') reads which file a point is
    in, and in the gap between two file sections it is in none. live-read waited 8 s for a file
    under its probe while the reader had stopped on a gap. Ask by geometry (the first section
    whose bottom is below the point) instead.
  - raw wait on a live page: a waitForFunction / waitForSelector in a check function that opens
    /worktree or watches __refreshed. A live refresh swaps <main> or a lazy load fills it while
    the raw wait polls, so it passes on the old node or reads the gap. Use liveWait / liveSee
    (scripts/lib/click-lib.mjs): they wait for live quiet, re-arm on a swap and dump the page
    state on a timeout.
A line carrying `// wait-may-time-out: <reason>`, `// one-point: <reason>` or
`// raw-wait: <reason>`, or the line before it, passes (a wait retried by its own loop, a check of
what is drawn at a point, the red half of a swap case).

  python3 scripts/lint/browser-wait-check.py              check the tree
  python3 scripts/lint/browser-wait-check.py --self-test  prove each case goes red
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "scripts"
SWALLOW = re.compile(
    r"\.catch\(\s*\(\s*\w*\s*\)\s*=>\s*(?:\{\s*\}|null|undefined|false)\s*\)", re.S
)
WAIT = re.compile(r"\.waitFor(?:Function|Selector|URL)\(|\breloadUntil\(|\bpoll\(|\bready\(")
PAIRS = {")": 1, "]": 1, "}": 1, "(": -1, "[": -1, "{": -1}
# The libs converted to liveWait/liveSee. basket-lib and pages-lib still hold raw waits: add them
# here as they are converted.
LIVE_LIBS = {
    "checkpoint-lib.mjs",
    "viewedmigrate-lib.mjs",
    "clickswap-lib.mjs",
    "difffind-lib.mjs",
    "review-lib.mjs",
    "scroll-lib.mjs",
    "ui-lib.mjs",
}
RAW = re.compile(r"\.waitFor(?:Function|Selector)\(")
LIVE = re.compile(r"/worktree\b|__refreshed")
FUNC = re.compile(r"^\s*(?:export\s+)?(?:async function \w+|const \w+ = (?:async )?\()", re.M)
POINT = re.compile(r"elementFromPoint\([^)]*\)\s*\??\s*\.closest\(\s*['\"`]section", re.S)


def _receiver(text: str, end: int) -> str:
    """The expression a .catch at `end` is chained on: back to its statement or enclosing
    bracket, stepping over the bodies of the calls in the chain."""
    depth = 0
    i = end - 1
    while i >= 0:
        c = text[i]
        depth += PAIRS.get(c, 0)
        if depth < 0 or (depth == 0 and c == ";"):
            break
        if depth == 0 and c == "\n" and text[:i].rstrip()[-1:] in (";", "{", "}", ""):
            break
        i -= 1
    return text[i + 1 : end]


def _marked(lines: list[str], no: int, mark: str) -> bool:
    return any(mark in lines[i] for i in (no - 1, no - 2) if 0 <= i < len(lines))


def problems(files: dict[str, str]) -> list[str]:
    bad = []
    for name, text in sorted(files.items()):
        lines = text.splitlines()
        for m in SWALLOW.finditer(text):
            stmt = _receiver(text, m.start())
            no = text.count("\n", 0, m.start()) + 1
            if WAIT.search(stmt) and not _marked(lines, no, "wait-may-time-out:"):
                bad.append(f"{name}:{no}: a wait whose timeout is swallowed, let it fail")
        if Path(name).name in LIVE_LIBS:
            starts = [m.start() for m in FUNC.finditer(text)]
            for a, b in zip([0, *starts], [*starts, len(text)]):
                if not LIVE.search(text[a:b]):
                    continue
                for m in RAW.finditer(text, a, b):
                    no = text.count("\n", 0, m.start()) + 1
                    if not _marked(lines, no, "raw-wait:"):
                        bad.append(f"{name}:{no}: a raw wait on a live page, use liveWait/liveSee")
        for m in POINT.finditer(text):
            no = text.count("\n", 0, m.start()) + 1
            if not _marked(lines, no, "one-point:"):
                bad.append(f"{name}:{no}: one point asked which file section it is in")
    return bad


def check_tree() -> int:
    files = {
        str(p.relative_to(ROOT)): p.read_text(encoding="utf-8")
        for p in sorted(SCRIPTS.rglob("*.mjs"))
        if "node_modules" not in p.parts
    }
    bad = problems(files)
    if not files:
        bad.append("no .mjs file under scripts/: the check reads nothing")
    for line in bad:
        print(line)
    if bad:
        return 1
    print(f"browser-wait-check: ok ({len(files)} files)")
    return 0


RAWPAGE = "async function c() {{\n  await p.goto(`${{b}}/worktree`);\n  {}\n}}\n"


def self_test() -> int:
    cases = {
        "wait-green": ("await p.waitForSelector('.x', { timeout: 5000 });\n", False),
        "wait-empty": ("await p.waitForSelector('.x').catch(() => {});\n", True),
        "wait-null": ("await p.waitForFunction(f, null, { t: 1 }).catch((e) => null);\n", True),
        "wait-split": ("await p.waitForFunction(\n  () => ok(),\n).catch(() => {});\n", True),
        "reload": ("await reloadUntil(p, there, null, 'x').catch(() => false);\n", True),
        "const": ("const tip = (p) => p.waitForFunction(f).catch(() => {});\n", True),
        "body-braces": (
            "const tip = (p) => p.waitForFunction((w) => {\n  return w;\n}, on).catch(() => {});\n",
            True,
        ),
        "after-block": (
            "if (a) {\n  await p.waitForSelector('.x');\n}\n"
            "const t = await q.$eval('.a', f).catch(() => null);\n",
            False,
        ),
        "reported": ("await p.waitForURL(/x/).catch(() => bad.push('stays'));\n", False),
        "not-a-wait": ("const t = await p.$eval('.a', f).catch(() => null);\n", False),
        "later-line": (
            "await p.waitForSelector('.y');\nconst v = await p.$eval('.b', g).catch(() => null);\n",
            False,
        ),
        "wait-marked": (
            "// wait-may-time-out: the loop retries\nawait p.waitForFunction(f).catch(() => {});\n",
            False,
        ),
        "raw-live": (RAWPAGE.format("await p.waitForSelector('.x');"), True),
        "raw-fn": (RAWPAGE.format("await p.waitForFunction(() => 1);"), True),
        "raw-helper": (RAWPAGE.format("await liveSee(p, '.x');"), False),
        "raw-marked": (
            RAWPAGE.format("await p.waitForSelector('.x'); // raw-wait: red half"),
            False,
        ),
        "raw-quiet": (
            RAWPAGE.format("await p.waitForSelector('.x');").replace("/worktree", "/log"),
            False,
        ),
        "point": (
            "const s = document.elementFromPoint(5, 4)?.closest('section[data-path]');\n",
            True,
        ),
        "point-split": (
            "const s = document.elementFromPoint(x, y)\n  ?.closest('section.file');\n",
            True,
        ),
        "point-marked": (
            "// one-point: what is drawn there\n"
            "const s = document.elementFromPoint(5, 4)?.closest('section.file');\n",
            False,
        ),
        "point-other": ("const a = document.elementFromPoint(5, 4)?.closest('a');\n", False),
    }
    failed = [n for n, (c, red) in cases.items() if bool(problems({"review-lib.mjs": c})) != red]
    print("browser-wait-check self-test", "FAILED: " + ", ".join(failed) if failed else "ok")
    return 1 if failed else 0


def main() -> int:
    return self_test() if "--self-test" in sys.argv[1:] else check_tree()


if __name__ == "__main__":
    sys.exit(main())
