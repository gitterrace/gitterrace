#!/usr/bin/env python3
"""target-prune: its self-test passes, and each guard removed (a mutant) fails it.

target-prune_test.py   exit 0 when every case holds, else one line per broken case
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
TOOL = Path(__file__).resolve().parent / "target-prune.py"

# name -> (text in the tool, replacement). Each removes one guard or one liveness rule.
MUTANTS = {
    "lock guard": (
        "        except OSError:\n            return False\n        live: set[str]",
        "        except OSError:\n            pass\n        live: set[str]",
    ),
    "pgrep guard": (
        "        if rc != 1:\n            return False",
        "        if rc == 99:\n            return False",
    ),
    # Second defect caught: any fake process whose executable name is not what pgrep -x matches
    # (exec -a renames argv[0] only), so a green run could rest on some other real cargo.
    "fake named cargo": (
        'fake = fake_dir / "cargo"',
        'fake = fake_dir / "cargx"',
    ),
    "probe timeout": (
        "cmd, capture_output=True, text=True, timeout=PROBE_SECONDS",
        "cmd, capture_output=True, text=True",
    ),
    "no list no prune": (
        "    if live is None:\n        return [",
        "    if live is None and False:\n        return [",
    ),
    "busy gate": (
        '    if not quiet():\n        return "\\n".join',
        "    if False:\n        return \"\\n\".join",
    ),
    "live fingerprint": (
        "            if last_used(d) >= cutoff:",
        "            if False:",
    ),
    "newest kept": ("    for d in kids[1:]:", "    for d in kids:"),
    "running kept": ("        if str(d) in live:", "        if False:"),
    "dry run": (
        "        if self.dry_run:\n            return",
        "        if False:\n            return",
    ),
    "ci guard": (
        '    if os.environ.get("CI"):\n        return None',
        "    if False:\n        return None",
    ),
}


def self_test(tool: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, "-B", str(tool), "--self-test"],
        capture_output=True,
        text=True,
        timeout=120,
    )


def main() -> int:
    bad: list[str] = []
    r = self_test(TOOL)
    if r.returncode != 0 or "self-test OK" not in r.stdout:
        bad.append(
            f"target-prune --self-test failed: {(r.stdout + r.stderr).strip()[-400:]}"
        )
    src = TOOL.read_text()
    with tempfile.TemporaryDirectory() as tmp:
        for name, (old, new) in MUTANTS.items():
            if src.count(old) != 1:
                bad.append(f"mutant {name!r} no longer applies to target-prune.py")
                continue
            mutant = Path(tmp) / "target-prune.py"
            mutant.write_text(src.replace(old, new))
            if self_test(mutant).returncode == 0:
                bad.append(f"the self-test passes with the {name} removed")
    for line in bad:
        print(line)
    if not bad:
        print("target-prune_test: ok")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
