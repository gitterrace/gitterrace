#!/usr/bin/env python3
"""Fail when a workflow names a local action that does not exist.

`uses: ./.github/actions/<x>` is resolved only by the hosted run, so a composite action that was
renamed or deleted while a workflow still names it passes actionlint and every local gate and
fails on the runner. Each such path must hold an action.yml or action.yaml. Composite actions
that no workflow names are not reported here.

  python3 scripts/lint/workflow-actions-check.py              check the tree
  python3 scripts/lint/workflow-actions-check.py --self-test  prove a missing action goes red
"""

from __future__ import annotations

import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
USES = re.compile(r"^\s*(?:-\s+)?uses:\s*['\"]?(\./\.github/actions/[^\s'\"#]+)", re.M)


def problems(root: Path) -> list[str]:
    bad = []
    files = sorted((root / ".github").glob("workflows/*.y*ml"))
    files += sorted((root / ".github/actions").glob("*/action.y*ml"))
    for f in files:
        for m in USES.finditer(f.read_text()):
            path = m.group(1).rstrip("/")
            d = root / path
            if not (d / "action.yml").is_file() and not (d / "action.yaml").is_file():
                line = f.read_text()[: m.start(1)].count("\n") + 1
                bad.append(f"{f.relative_to(root)}:{line}: {path} has no action.yml or action.yaml")
    return bad


def self_test() -> int:
    bad = []
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        (root / ".github/workflows").mkdir(parents=True)
        act = root / ".github/actions/rust-toolchain"
        act.mkdir(parents=True)
        (act / "action.yml").write_text("name: x\n")
        wf = root / ".github/workflows/ci.yml"
        wf.write_text("steps:\n  - uses: ./.github/actions/rust-toolchain\n")
        if problems(root):
            bad.append("an existing action was reported")
        wf.write_text("steps:\n  - uses: ./.github/actions/rust\n")
        if "actions/rust has no" not in " ".join(problems(root)):
            bad.append("a workflow naming a renamed action was not reported")
        wf.write_text("steps:\n  - uses: ./.github/actions/rust-toolchain\n")
        (act / "action.yml").rename(act / "readme.md")
        if not problems(root):
            bad.append("a deleted action.yml was not reported")
    for b in bad:
        print("workflow-actions-check self-test FAILED:", b)
    if not bad:
        print("workflow-actions-check self-test ok")
    return 1 if bad else 0


def main() -> int:
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    if sys.argv[1:]:
        print("usage: workflow-actions-check.py [--self-test]", file=sys.stderr)
        return 2
    bad = problems(ROOT)
    for b in bad:
        print("workflow-actions-check:", b)
    if not bad:
        print("workflow-actions-check ok")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
