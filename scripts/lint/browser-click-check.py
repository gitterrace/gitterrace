#!/usr/bin/env python3
"""Fail when a browser check clicks on a live page without a click helper.

A live refresh swaps <main> under a click that starts in it: the press lands on the old node, the
release on the new one, no click event fires and nothing happens. A write is never sent (Mark all
viewed in checkpoint-since-tab) or a link never opens (its Since checkpoint tab, the same case a
run later). The helpers in scripts/lib/click-lib.mjs click, wait for what the click is for and
click the fresh node again when a refresh ate the press: clickSaving (a POST), clickOpening (a
page) and clickThrough (any awaited effect).

Two rules, both read from the code, not listed here:
  - live pages: the routes whose handler renders a page with a live Mode of how "refresh"
    (crates/gitterrace-web/src/live.rs, routes.rs). A check function that opens one of them
    may not click with plain .click( / .check( / .uncheck( at all.
  - write controls: every delegated document-level click or change handler in static/ that
    sends a request names its targets through closest("...") or classList.contains("...").
    Clicking one of those with a plain click fails on any page.
A line carrying `// plain-click: <reason>` passes (a case that counts its saves itself, or the
red half of click-swap).

  python3 scripts/lint/browser-click-check.py              check the tree
  python3 scripts/lint/browser-click-check.py --self-test  prove each case goes red
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STATIC = ROOT / "crates/gitterrace-web/static"
SRC = ROOT / "crates/gitterrace-web/src"
CHECKS = ROOT / "scripts/verify/browser"
HANDLER = re.compile(r'document\.addEventListener\("(?:click|change)",\s*function')
WRITES = re.compile(r"\bpost\(|\bfetch\(")
CLICK = re.compile(r"\.(?:click|check|uncheck)\(")
HELPERS = ("clickSaving", "clickOpening", "clickThrough", "plain-click:")
FUNC = re.compile(r"^\s*(?:export\s+)?async function \w+|^\s*const \w+ = async", re.M)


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


def live_routes(live_rs: str, rust: dict[str, str], routes_rs: str) -> set[str]:
    """Paths of the pages a live refresh swaps: a handler that renders a refresh Mode."""
    modes = re.findall(r'const (\w+): Self = Self \{ how: "refresh"', live_rs)
    out: set[str] = set()
    for text in rust.values():
        for mode in modes:
            for hit in re.finditer(rf"Mode::{mode}\b", text):
                fns = re.findall(r"\bfn (\w+)", text[: hit.start()])
                if fns:
                    pat = rf'\.route\("([^"]+)",\s*get\({fns[-1]}\)\)'
                    out |= set(re.findall(pat, routes_rs))
    return out


def problems(sources: list[str], checks: dict[str, str], live: set[str]) -> list[str]:
    want = targets(sources)
    bad = [] if want else ["no write handler found in static/: the check reads nothing"]
    if not live:
        bad.append(
            "no live refresh page found in crates/gitterrace-web/src: the check reads nothing"
        )
    opens = [re.compile(rf"{re.escape(r)}(?![\w/-])") for r in live]
    for fname, text in sorted(checks.items()):
        held = {n for n, v in re.findall(r"const (\w+) = '([^']+)'", text) if _hits(v, want)}
        starts = [m.start() for m in FUNC.finditer(text)]
        spans = list(zip([0, *starts], [*starts, len(text)]))
        for a, b in spans:
            body = text[a:b]
            fn_live = any(o.search(body) for o in opens) or re.search(r"\bKEY\b", body)
            page: bool | None = None  # what the last goto in this function opened
            for i, line in enumerate(body.splitlines()):
                if re.search(r"\.goto\(", line):
                    page = any(o.search(line) for o in opens) or bool(re.search(r"\bKEY\b", line))
                if not CLICK.search(line) or any(h in line for h in HELPERS):
                    continue
                on_live = fn_live if page is None else page
                no = text[:a].count("\n") + i + 1
                arg = re.search(r"\.(?:click|check|uncheck)\(\s*([^)]*)\)", line)
                loc = re.search(r"locator\('([^']+)'\)", line)
                sel = " ".join(x for x in (arg and arg.group(1), loc and loc.group(1)) if x)
                if _hits(sel, want) or any(re.search(rf"\b{n}\b", sel) for n in held):
                    bad.append(f"{fname}:{no}: a write control clicked without clickSaving")
                elif on_live:
                    bad.append(f"{fname}:{no}: a plain click on a live page, use a click helper")
    return bad


def _hits(sel: str, want: set[str]) -> bool:
    return any(re.search(re.escape(t) + r"(?![\w-])", sel) for t in want)


def check_tree() -> int:
    srcs = [p.read_text(encoding="utf-8") for p in sorted(STATIC.glob("*.js"))]
    rust = {str(p): p.read_text(encoding="utf-8") for p in sorted(SRC.rglob("*.rs"))}
    live = live_routes(
        (SRC / "live.rs").read_text(encoding="utf-8"),
        rust,
        (SRC / "routes.rs").read_text(encoding="utf-8"),
    )
    checks = {p.name: p.read_text(encoding="utf-8") for p in sorted(CHECKS.glob("*.mjs"))}
    bad = problems(srcs, checks, live)
    for line in bad:
        print(line)
    if bad:
        return 1
    print(
        f"browser-click-check: ok ({len(targets(srcs))} write targets, "
        f"live pages {', '.join(sorted(live))})"
    )
    return 0


JS = (
    'document.addEventListener("click", function (e) {\n'
    '  var b = e.target.closest("[data-save], .keep");\n  post("/x", {});\n});\n'
    'document.addEventListener("change", function (e) {\n'
    '  if (e.target.classList.contains("tick")) fetch("/y");\n});\n'
    'document.addEventListener("click", function (e) {\n'
    '  if (e.target.closest(".open")) panel();\n});\n'
)
LIVE_RS = 'const LIVE: Self = Self { how: "refresh", on: "x" };\n'
LIVE_RS += 'const QUIET: Self = Self { how: "notice", on: "x" };\n'
HANDLERS = {
    "a.rs": "fn wt() { chrome().live(Mode::LIVE) }\nfn log() { chrome().live(Mode::QUIET) }\n",
    "b.rs": "fn other() { mod_x::wt() }\n",
}
ROUTES = '.route("/live", get(wt))\n.route("/log", get(log))\n.route("/live/find", get(x::wt))\n'


def self_test() -> int:
    live = live_routes(LIVE_RS, HANDLERS, ROUTES)
    page = "async function c() {{\n  await p.goto(`${{b}}{path}`);\n  {click}\n}}\n"
    cases = {
        "green": ("await clickSaving(p, '[data-save]', /x/);\nawait p.click('.open');\n", False),
        "attr": ("await p.click('[data-save]');\n", True),
        "class": ("await p.locator('section .keep').click();\n", True),
        "check": ("await p.locator('li input.tick').check();\n", True),
        "held": ("const box = 'li input.tick';\nawait q.click(box);\n", True),
        "marked": ("await p.click('[data-save]'); // plain-click: counts its saves\n", False),
        "prefix": ("await p.click('.keeper');\n", False),
        "live-link": (page.format(path="/live", click="await p.click('.tabs a');"), True),
        "live-helper": (
            page.format(path="/live", click="await clickOpening(p, 'a', '#x');"),
            False,
        ),
        "quiet-page": (page.format(path="/log", click="await p.click('.tabs a');"), False),
        "live-prefix": (page.format(path="/lively", click="await p.click('.tabs a');"), False),
        "left-live": (
            page.format(path="/live", click="await p.goto(`${b}/log`);\n  await p.click('a');"),
            False,
        ),
        "back-on-live": (
            page.format(path="/log", click="await p.goto(`${b}/live`);\n  await p.click('a');"),
            True,
        ),
    }
    failed = [n for n, (c, red) in cases.items() if bool(problems([JS], {"c.mjs": c}, live)) != red]
    if live != {"/live"}:
        failed.append(f"live routes {sorted(live)}")
    if not problems([JS.replace("post(", "nopost(").replace("fetch(", "nofetch(")], {}, live):
        failed.append("no-writes")
    if not problems([JS], {}, set()):
        failed.append("no-live")
    print("browser-click-check self-test", "FAILED: " + ", ".join(failed) if failed else "ok")
    return 1 if failed else 0


def main() -> int:
    return self_test() if "--self-test" in sys.argv[1:] else check_tree()


if __name__ == "__main__":
    sys.exit(main())
