#!/usr/bin/env python3
"""Fail when a browser check clicks a write control without clickSaving.

A live refresh swaps <main> under a click that starts in it: the press lands on the old node, the
release on the new one, no click event fires and the write is never sent. The case then fails
much later on a missing mark, as checkpoint-since-tab did. clickSaving in
scripts/lib/browser-lib.mjs waits for the page to settle, clicks, waits for the POST, and clicks
the fresh node again when a refresh ate the press.

The write controls are read from the static scripts, not listed here: every delegated
document-level click or change handler that sends a request (post( or fetch() names its targets
through closest("...") or classList.contains("..."). A check line that clicks or checks one of
those targets with plain .click( / .check( fails, unless the line carries
`// plain-click: <reason>` (a page with no write, or a case that counts the saves itself).

  python3 scripts/lint/browser-click-check.py              check the tree
  python3 scripts/lint/browser-click-check.py --self-test  prove each case goes red
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STATIC = ROOT / "crates/gitterrace-web/static"
CHECKS = ROOT / "scripts/verify/browser"
HANDLER = re.compile(r'document\.addEventListener\("(?:click|change)",\s*function')
WRITES = re.compile(r"\bpost\(|\bfetch\(")
CLICK = re.compile(r"\.(?:click|check)\(")


def handler_body(src: str, start: int) -> str:
    """The function body that opens after `start`, by brace depth."""
    i = src.index("{", start)
    depth = 0
    for j in range(i, len(src)):
        depth += {"{": 1, "}": -1}.get(src[j], 0)
        if depth == 0:
            return src[i : j + 1]
    return src[i:]


def targets(sources: list[str]) -> set[str]:
    """Selector tokens of every delegated handler that writes: attributes and classes."""
    out: set[str] = set()
    for src in sources:
        for m in HANDLER.finditer(src):
            body = handler_body(src, m.end())
            if not WRITES.search(body):
                continue
            for sel in re.findall(r'closest\("([^"]+)"\)', body):
                out |= set(re.findall(r"\[data-[\w-]+\]|\.[\w-]+", sel))
            out |= {"." + c for c in re.findall(r'classList\.contains\("([\w-]+)"\)', body)}
    return out


def problems(sources: list[str], checks: dict[str, str]) -> list[str]:
    want = targets(sources)
    bad = [] if want else ["no write handler found in static/: the check reads nothing"]
    for fname, text in sorted(checks.items()):
        lines = text.splitlines()
        # A selector held in a const is clicked by name: resolve those names per file.
        held = {n: v for n, v in re.findall(r"const (\w+) = '([^']+)'", text) if _hits(v, want)}
        for no, line in enumerate(lines, 1):
            if not CLICK.search(line) or "clickSaving" in line or "plain-click:" in line:
                continue
            arg = re.search(r"\.(?:click|check)\(\s*([^)]*)\)", line)
            loc = re.search(r"locator\('([^']+)'\)", line)
            sel = " ".join(x for x in (arg and arg.group(1), loc and loc.group(1)) if x)
            if _hits(sel, want) or any(re.search(rf"\b{n}\b", sel) for n in held):
                bad.append(f"{fname}:{no}: a write control clicked without clickSaving")
    return bad


def _hits(sel: str, want: set[str]) -> bool:
    return any(re.search(re.escape(t) + r"(?![\w-])", sel) for t in want)


def check_tree() -> int:
    srcs = [p.read_text(encoding="utf-8") for p in sorted(STATIC.glob("*.js"))]
    checks = {p.name: p.read_text(encoding="utf-8") for p in sorted(CHECKS.glob("*.mjs"))}
    bad = problems(srcs, checks)
    for line in bad:
        print(line)
    if bad:
        return 1
    print(f"browser-click-check: ok ({len(targets(srcs))} write targets)")
    return 0


JS = (
    'document.addEventListener("click", function (e) {\n'
    '  var b = e.target.closest("[data-save], .keep");\n  post("/x", {});\n});\n'
    'document.addEventListener("change", function (e) {\n'
    '  if (e.target.classList.contains("tick")) fetch("/y");\n});\n'
    'document.addEventListener("click", function (e) {\n'
    '  if (e.target.closest(".open")) panel();\n});\n'
)


def self_test() -> int:
    cases = {
        "green": ("await clickSaving(p, '[data-save]', /x/);\nawait p.click('.open');\n", False),
        "attr": ("await p.click('[data-save]');\n", True),
        "class": ("await p.locator('section .keep').click();\n", True),
        "check": ("await p.locator('li input.tick').check();\n", True),
        "held": ("const box = 'li input.tick';\nawait q.click(box);\n", True),
        "marked": ("await p.click('[data-save]'); // plain-click: counts its saves\n", False),
        "prefix": ("await p.click('.keeper');\n", False),
    }
    failed = [n for n, (c, red) in cases.items() if bool(problems([JS], {"c.mjs": c})) != red]
    if not problems([JS.replace("post(", "nopost(").replace("fetch(", "nofetch(")], {}):
        failed.append("no-writes")
    print("browser-click-check self-test", "FAILED: " + ", ".join(failed) if failed else "ok")
    return 1 if failed else 0


def main() -> int:
    return self_test() if "--self-test" in sys.argv[1:] else check_tree()


if __name__ == "__main__":
    sys.exit(main())
