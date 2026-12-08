#!/usr/bin/env python3
"""Fail when a menu, picker or dialog box is built outside static/app.js.

Every overlay is made by gtUi (overlay, dialog, menu, picker) so the roles, Escape, kbd hints and
focus return are defined once. Outside app.js this refuses:
  - an element class string starting "ov " or "ov-back" (a hand-built overlay box)
  - setting role menu, menuitem or listbox by hand (a hand-built menu)
  - a call to gtOverlay.open (the low level entry only app.js and nav.js's record may use)

  python3 scripts/lint/overlay-one-way-check.py              check the tree
  python3 scripts/lint/overlay-one-way-check.py --self-test  prove each case goes red
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STATIC = ROOT / "crates/gitterrace-web/static"
HOME = "app.js"
RULES = [
    (
        re.compile(r"""["']ov(-back)?[ "']"""),
        "builds an overlay box by hand, use gtUi.overlay/dialog/menu",
    ),
    (
        re.compile(
            r"""setAttribute\(\s*["']role["']\s*,\s*["'](menu|menuitem|listbox|option)["']"""
        ),
        "sets a menu role by hand, use gtUi.menu/picker",
    ),
    (re.compile(r"\bgtOverlay\.open\("), "opens an overlay directly, use gtUi"),
]


def problems(files: dict[str, str]) -> list[str]:
    bad = []
    for name, text in sorted(files.items()):
        if name == HOME:
            continue
        for n, line in enumerate(text.splitlines(), 1):
            code = line.split("//")[0]
            for rx, why in RULES:
                if rx.search(code):
                    bad.append(f"{name}:{n}: {why}")
    return bad


def check_tree() -> int:
    files = {p.name: p.read_text(encoding="utf-8") for p in sorted(STATIC.glob("*.js"))}
    bad = problems(files)
    for line in bad:
        print(line)
    if bad:
        return 1
    print(f"overlay-one-way-check: ok ({len(files)} scripts)")
    return 0


def self_test() -> int:
    green = problems({"a.js": 'var b = el("div", "box");', "app.js": 'el("div", "ov x")'})
    box = problems({"a.js": 'var b = el("div", "ov send");'})
    back = problems({"a.js": 'var d = el("dialog", "ov-back x");'})
    role = problems({"a.js": 'li.setAttribute("role", "menuitem");'})
    direct = problems({"a.js": 'window.gtOverlay.open("x", t, b, {});'})
    ok = not green and box and back and role and direct
    print("overlay-one-way-check self-test", "ok" if ok else "FAILED")
    return 0 if ok else 1


def main() -> int:
    return self_test() if "--self-test" in sys.argv[1:] else check_tree()


if __name__ == "__main__":
    sys.exit(main())
