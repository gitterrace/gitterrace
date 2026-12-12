#!/usr/bin/env python3
"""Fail when apt-run.sh no longer sets aside the third-party apt sources before an index refresh.

A runner image ships lists for packages.microsoft.com and the like. One 403 or unsigned release
there fails `apt-get update` for the whole run, though no install needs them. The check feeds
`apt-run.sh foreign` a directory with an Ubuntu list, a mirror list and a Microsoft list, and
holds that only the Microsoft one is renamed. It also holds the install path to calling it.

  python3 scripts/lint/apt-sources-check.py              check the script
  python3 scripts/lint/apt-sources-check.py --self-test  prove a script that keeps all goes red
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/dev/apt-run.sh"
FILES = {
    "ubuntu.sources": "Types: deb\nURIs: mirror+file:/etc/apt/apt-mirrors.txt\nSuites: noble\n",
    "esm.list": "deb https://esm.ubuntu.com/apps/ubuntu noble-apps-security main\n",
    "microsoft-prod.list": "deb https://packages.microsoft.com/ubuntu/24.04/prod noble main\n",
    "ppa.sources": "Types: deb\nURIs: https://ppa.launchpadcontent.net/x/y/ubuntu\nSuites: noble\n",
}
ASIDE = {"microsoft-prod.list", "ppa.sources"}


def problems(script: Path) -> list[str]:
    text = script.read_text(encoding="utf-8")
    bad = []
    with tempfile.TemporaryDirectory() as d:
        for name, body in FILES.items():
            Path(d, name).write_text(body, encoding="utf-8")
        run = subprocess.run(
            ["bash", str(script), "foreign", d],
            env={**os.environ, "TEST_APT_SUDO": ""},
            capture_output=True,
            text=True,
        )
        left = {p.name for p in Path(d).iterdir() if not p.name.endswith(".disabled")}
        if run.returncode:
            bad.append(f"apt-run.sh foreign exits {run.returncode}: {run.stderr.strip()}")
        for name in sorted(set(FILES) - ASIDE - left):
            bad.append(f"{name} names an Ubuntu archive and must stay")
        for name in sorted(ASIDE & left):
            bad.append(f"{name} names no Ubuntu archive and must be set aside")
    attempt = text.split("try() {", 1)[-1]
    if attempt.find("set_aside_foreign") < 0 or attempt.find("set_aside_foreign") > attempt.find(
        "apt-get update"
    ):
        bad.append("an install attempt must set the foreign sources aside before apt-get update")
    return bad


def check_tree() -> int:
    bad = problems(SCRIPT)
    for line in bad:
        print(line)
    if bad:
        return 1
    print("apt-sources-check: ok")
    return 0


def self_test() -> int:
    ok = not problems(SCRIPT)
    with tempfile.TemporaryDirectory() as d:
        keeps = Path(d, "apt-run.sh")
        keeps.write_text("set_aside_foreign() { :; }\ntry() {\n apt-get update\n}\n")
        red = problems(keeps)
        ok = ok and len(red) >= 3
    print("apt-sources-check self-test", "ok" if ok else "FAILED")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(self_test() if "--self-test" in sys.argv else check_tree())
