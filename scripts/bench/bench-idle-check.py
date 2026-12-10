#!/usr/bin/env python3
"""Refuses to start a bench on a machine that is not idle. It only reads: the load average and
the CPU idle share over a window (`top -l` on macOS, /proc/stat on Linux, any other system
reads as busy because nothing can be measured). It never pauses, signals or reconfigures anything. A busy
machine is fixed by rebooting it and starting the bench before anything else runs.

  bench-idle-check.py              check the machine, exit 0 when idle, 1 when busy
  bench-idle-check.py --self-test  run the rules on fake readings, no machine needed
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import time

# 1-minute load average under this share of the core count.
MAX_LOAD_PER_CORE = 0.25
# Mean CPU idle over the window, in percent.
MIN_IDLE_PCT = 95.0
WINDOW_SECS = 30
SAMPLES = 3
IDLE_RE = re.compile(r"CPU usage:.*?([\d.]+)%\s*idle")


def parse_idle_pcts(text: str) -> list[float]:
    """Every `CPU usage: ... N% idle` reading in `top -l` output."""
    return [float(m) for m in IDLE_RE.findall(text)]


def verdict(load: float | None, cores: int, idles: list[float]) -> list[str]:
    """What keeps the machine from counting as idle. Empty means idle. A missing reading is a
    reason, never a pass."""
    why = []
    limit = cores * MAX_LOAD_PER_CORE
    if load is None:
        why.append("no load average reading")
    elif load >= limit:
        why.append(f"load average {load:.2f} is not under {limit:.2f}")
    if not idles:
        why.append("no CPU idle reading")
    else:
        mean = sum(idles) / len(idles)
        if mean < MIN_IDLE_PCT:
            why.append(f"CPU idle {mean:.1f}% over the window is under {MIN_IDLE_PCT:.0f}%")
    return why


def proc_stat_cpu() -> tuple[int, int] | None:
    """(idle, total) jiffies from the aggregate cpu line of /proc/stat."""
    try:
        with open("/proc/stat", encoding="ascii") as f:
            fields = [int(x) for x in f.readline().split()[1:]]
    except (OSError, ValueError):
        return None
    if len(fields) < 5:
        return None
    return fields[3] + fields[4], sum(fields[:8])


def idle_pcts_linux(gap: int) -> list[float]:
    """Idle share of each gap-second interval, from /proc/stat deltas."""
    prev = proc_stat_cpu()
    pcts: list[float] = []
    for _ in range(SAMPLES):
        time.sleep(gap)
        cur = proc_stat_cpu()
        if prev is None or cur is None or cur[1] <= prev[1]:
            return []
        pcts.append(100.0 * (cur[0] - prev[0]) / (cur[1] - prev[1]))
        prev = cur
    return pcts


def read_machine() -> tuple[float | None, int, list[float]]:
    try:
        load: float | None = os.getloadavg()[0]
    except OSError:
        load = None
    gap = max(1, WINDOW_SECS // SAMPLES)
    if sys.platform.startswith("linux"):
        return load, os.cpu_count() or 1, idle_pcts_linux(gap)
    if sys.platform != "darwin":
        return load, os.cpu_count() or 1, []
    out = subprocess.run(
        ["top", "-l", str(SAMPLES + 1), "-s", str(gap), "-n", "0"],
        capture_output=True,
        text=True,
        check=False,
    ).stdout
    # The first top sample is the average since boot, so it is dropped.
    return load, os.cpu_count() or 1, parse_idle_pcts(out)[1:]


def self_test() -> int:
    ok = True
    top = "CPU usage: 3.0% user, 2.0% sys, 95.0% idle\nCPU usage: 1.0% user, 1.0% sys, 98.0% idle\n"
    ok &= parse_idle_pcts(top) == [95.0, 98.0]
    ok &= parse_idle_pcts("nothing") == []
    ok &= verdict(0.5, 8, [99.0, 98.0]) == []
    ok &= len(verdict(2.0, 8, [99.0])) == 1
    ok &= len(verdict(0.5, 8, [80.0, 90.0])) == 1
    ok &= len(verdict(None, 8, [])) == 2
    ok &= len(verdict(9.0, 8, [10.0])) == 2
    print("bench-idle-check: self-test " + ("ok" if ok else "FAILED"))
    return 0 if ok else 1


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        return self_test()
    if {"-h", "--help"} & set(sys.argv[1:]):
        print(__doc__)
        return 0
    load, cores, idles = read_machine()
    why = verdict(load, cores, idles)
    for w in why:
        print(f"bench-idle-check: busy: {w}", file=sys.stderr)
    if why:
        print("Reboot, wait for login items to settle, and start the bench first.", file=sys.stderr)
        return 1
    print("bench-idle-check: idle")
    return 0


if __name__ == "__main__":
    sys.exit(main())
