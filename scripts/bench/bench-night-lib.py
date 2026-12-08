#!/usr/bin/env python3
"""The unattended nightly bench: when the machine is idle enough to start, which runs count, and
the warning when too many nights in a row gave no clean run. Pure functions over plain values, so
the self-test needs no machine and no benchmark. Imported, not run."""

from __future__ import annotations

import re
import subprocess
import sys
from typing import Any

Json = dict[str, Any]

# A bench starts only after the keyboard and mouse sat untouched this long.
MIN_IDLE_SECS = 600
# A night without a clean run is no-data. This many in a row is worth a warning.
WARN_NIGHTS = 3
HID_IDLE = re.compile(r'"HIDIdleTime"\s*=\s*(\d+)')


def parse_hid_idle(text: str) -> float | None:
    """Seconds since the last input event, from `ioreg -c IOHIDSystem`. HIDIdleTime counts
    nanoseconds. None when the text has no reading, which is never read as idle."""
    m = HID_IDLE.search(text)
    return int(m.group(1)) / 1e9 if m else None


def input_idle_secs() -> float | None:
    out = subprocess.run(
        ["ioreg", "-c", "IOHIDSystem"], capture_output=True, text=True, check=False
    ).stdout
    return parse_hid_idle(out)


def may_start(idle: float | None, load: float, max_load: float) -> bool:
    """Idle long enough and the load average under the limit. No reading is a no."""
    return idle is not None and idle >= MIN_IDLE_SECS and load < max_load


def night_verdict(run: Json, foreign_errs: list[str]) -> str:
    """`clean` or `no-data`. A run that saw foreign CPU over budget, or that retried an idle
    window and still read busy, is dropped whole: a noisy number would move a regression gate."""
    noisy = bool(foreign_errs) or any(
        n
        for r in (run.get("repos") or {}).values()
        for k, n in (r.get("idle") or {}).items()
        if k.endswith("_retries")
    )
    return "no-data" if noisy else "clean"


def record_night(ledger: list[Json], day: str, verdict: str) -> list[Json]:
    """The ledger with `day` set to `verdict`, one entry per day, a clean one never overwritten
    by a later noisy run of the same day."""
    out = [e for e in ledger if e["day"] != day]
    prior = [e for e in ledger if e["day"] == day]
    keep = "clean" if verdict == "clean" or any(e["verdict"] == "clean" for e in prior) else verdict
    return sorted(out + [{"day": day, "verdict": keep}], key=lambda e: e["day"])


def stale_warning(ledger: list[Json]) -> str | None:
    """A warning once the last WARN_NIGHTS recorded nights hold no clean run."""
    last = ledger[-WARN_NIGHTS:]
    if len(last) == WARN_NIGHTS and all(e["verdict"] != "clean" for e in last):
        return f"no clean nightly bench in {WARN_NIGHTS} nights (since {last[0]['day']})"
    return None


def night_test() -> bool:
    """Idle detection, the noisy-run drop and the three-night warning, each red and green."""
    ok = parse_hid_idle('  | "HIDIdleTime" = 1500000000000') == 1500.0
    ok &= parse_hid_idle("no reading") is None
    ok &= may_start(1500.0, 0.5, 5.0) and not may_start(30.0, 0.5, 5.0)
    ok &= not may_start(None, 0.0, 5.0) and not may_start(1500.0, 9.0, 5.0)
    quiet = {"repos": {"r": {"idle": {"cpu_pct_retries": 0}}}}
    ok &= night_verdict(quiet, []) == "clean"
    ok &= night_verdict(quiet, ["r: index saw foreign CPU"]) == "no-data"
    ok &= (
        night_verdict({"repos": {"r": {"idle": {"cpu_pct_events_client_retries": 2}}}}, [])
        == "no-data"
    )
    ledger: list[Json] = []
    for day, v in (("07-01", "no-data"), ("07-02", "no-data")):
        ledger = record_night(ledger, day, v)
    ok &= stale_warning(ledger) is None
    ledger = record_night(ledger, "07-03", "no-data")
    ok &= "3 nights" in (stale_warning(ledger) or "")
    ledger = record_night(ledger, "07-04", "clean")
    ok &= stale_warning(ledger) is None
    ledger = record_night(ledger, "07-04", "no-data")
    ok &= ledger[-1]["verdict"] == "clean" and len(ledger) == 4
    return bool(ok)


if __name__ == "__main__":
    good = night_test()
    print("night self-test", "ok" if good else "FAILED")
    sys.exit(0 if good else 1)
