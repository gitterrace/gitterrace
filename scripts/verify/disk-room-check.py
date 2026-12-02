#!/usr/bin/env python3
"""Fail a CI job before its gate when the runner has too little disk room for the floor.

The kit's disk floor (vendor/schwarzwald/kit/tools/disk-floor.py) refuses a gate below
`[disk] floor_gib` free. A hosted ubuntu runner starts at about that much, so a run that writes a
little more than the last one flipped make check red with every test green. The disk-room action
(.github/actions/disk-room) clears the runner's unused preinstalled toolchains first, then runs
this: it needs the floor plus MARGIN_GIB free on the checkout's disk and the temp disk, so the
gate starts with room to write. Under act (ACT set) the local machine's disk is not the runner's
and only the floor itself is asked for.

  python3 scripts/verify/disk-room-check.py               check this runner
  python3 scripts/verify/disk-room-check.py --workflows   every job that runs make has the action
  python3 scripts/verify/disk-room-check.py --self-test   red and green on planted values
"""

from __future__ import annotations

import importlib.util
import os
import re
import shutil
import sys
import tempfile
from collections.abc import Callable
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MARGIN_GIB = 8
GIB = 1 << 30
ACTION = "./.github/actions/disk-room"
WORKFLOWS = ROOT / ".github/workflows"


def _load(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        sys.exit(f"disk-room-check: cannot load {path}")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def short(paths: list[Path], floor: float, margin: float, free: Callable[[Path], int]) -> list[str]:
    """One line per path with less than floor + margin GiB free."""
    need = floor + margin
    return [
        f"disk-room: {free(p) / GIB:.1f} GiB free on the disk holding {p}, the gate needs "
        f"{need:g} (floor {floor:g} + margin {margin:g})"
        for p in paths
        if free(p) < need * GIB
    ]


def unroomed(text: str, jobs: Callable[[str], dict[str, str]]) -> list[str]:
    """Jobs that run make, the gate and its floor, without the disk-room action."""
    return [
        name
        for name, body in jobs(text).items()
        if re.search(r"^\s*-?\s*run:\s*make\b", body, re.M) and ACTION not in body
    ]


def check_runner() -> int:
    floor_mod = _load("diskfloor", ROOT / "vendor/schwarzwald/kit/tools/disk-floor.py")
    floor = floor_mod.floor_gib(ROOT)
    margin = 0 if os.environ.get("ACT") else MARGIN_GIB
    paths = [ROOT, Path(tempfile.gettempdir())]
    bad = short(paths, floor, margin, lambda p: shutil.disk_usage(p).free)
    for line in bad:
        print(line, file=sys.stderr)
    if not bad:
        print(f"disk-room: ok, {floor + margin:g} GiB or more free on {', '.join(map(str, paths))}")
    return 1 if bad else 0


def check_workflows() -> int:
    wl = _load("workflowlib", ROOT / "scripts/lib/workflow-lib.py")
    bad = [
        f"{wf.name}: job {j} runs make without {ACTION}"
        for wf in sorted(WORKFLOWS.glob("*.yml"))
        for j in unroomed(wf.read_text(encoding="utf-8"), wl.jobs)
    ]
    for line in bad:
        print(line)
    if not bad:
        print("disk-room-check: ok, every job that runs make clears room first")
    return 1 if bad else 0


def self_test() -> int:
    wl = _load("workflowlib", ROOT / "scripts/lib/workflow-lib.py")
    p = [Path("/a"), Path("/b")]
    sizes = {Path("/a"): 70 * GIB, Path("/b"): int(49.8 * GIB)}
    ok = short(p, 50, 8, lambda x: 70 * GIB) == []
    ok = ok and len(short(p, 50, 8, sizes.__getitem__)) == 1  # red: the run that failed
    ok = ok and len(short(p, 50, 8, lambda x: 57 * GIB)) == 2  # red: above the floor, no margin
    ok = ok and short(p, 50, 0, lambda x: 50 * GIB) == []
    job = (
        "jobs:\n  a:\n    steps:\n{}      - run: make check\n"
        "  b:\n    steps:\n      - run: cargo t\n"
    )
    ok = ok and unroomed(job.format(f"      - uses: {ACTION}\n"), wl.jobs) == []
    ok = ok and unroomed(job.format(""), wl.jobs) == ["a"]  # red: a make job without the action
    print("disk-room-check self-test", "ok" if ok else "FAILED")
    return 0 if ok else 1


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        return self_test()
    if "--workflows" in sys.argv[1:]:
        return check_workflows()
    return check_runner()


if __name__ == "__main__":
    sys.exit(main())
