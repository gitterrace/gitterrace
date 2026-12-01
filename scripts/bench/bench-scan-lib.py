#!/usr/bin/env python3
"""The working tree scans in an idle window with one /events client, for the benchmark harness.
Imported, not run.

With a tab listening, the server's only idle work is one working tree scan (a gix status) every
`watch.rescan_secs`. One scan of the same tree costs between about 110 and 320 ms of CPU on an
Apple Silicon laptop, depending on which cores the scheduler gives its threads, so a 60 s window
holds two scans and reads 0.5% or 1.0% for the same binary. Three such windows decided a release
gate. The window is traced instead: its CPU read every TICK_SECS, each burst is one scan, and
the window counts every scan at the cheapest one seen. That is the cost the product controls,
and a binary whose scans all got dearer still reads dearer. A window with no scan in it (a tiny
tree, or no watcher) keeps its plain reading.
"""

from __future__ import annotations

import ctypes
import importlib
import statistics
import sys
import time
from typing import Any

bl = importlib.import_module("bench-lib")
bm = importlib.import_module("bench-mem-lib")

Json = dict[str, Any]

# Seconds between two CPU reads, well under the shortest scan seen (about 100 ms).
TICK_SECS = 0.01
# A tick with this much CPU (ms) is busy: idle ticks of a listening server read under 0.1 ms.
BUSY_MS = 1.0
# Busy ticks further apart than this (seconds) are two bursts: one scan's threads keep it busy
# throughout, the next scan is `watch.rescan_secs` later.
GAP_SECS = 0.3
# A burst with less CPU than this (ms) is a heartbeat or a wakeup, not a scan.
SCAN_MIN_MS = 20.0
# The /events window is this many plain windows long: 240 s at the full 60 s holds eight scans
# of a 30 s rescan, so the cheapest one is the scan's own cost and not a draw of two.
EVENTS_WINDOWS = 4


def _timebase() -> float:
    """Nanoseconds per unit of proc_pid_rusage's CPU times (mach absolute time)."""

    class TB(ctypes.Structure):
        _fields_ = [("numerator", ctypes.c_uint32), ("denominator", ctypes.c_uint32)]

    tb = TB()
    if bm.LIBPROC is None or ctypes.CDLL(None).mach_timebase_info(ctypes.byref(tb)) != 0:
        return 0.0
    return tb.numerator / tb.denominator


NS_PER_UNIT = _timebase() if sys.platform == "darwin" else 0.0


def cpu_ms(pid: int) -> float:
    """CPU milliseconds of `pid`, at nanosecond grain on macOS (the scheduler's own count), at
    the clock tick elsewhere."""
    if NS_PER_UNIT:
        r = bm._RusageV4()
        if bm.LIBPROC.proc_pid_rusage(pid, bm.RUSAGE_V4, ctypes.byref(r)) == 0:
            return (r.v[0] + r.v[1]) * NS_PER_UNIT / 1e6
    return bl.cpu_secs(pid) * 1000


def trace(pid: int, secs: float, read: Any = cpu_ms) -> list[tuple[float, float]]:
    """(seconds into the window, CPU ms since the last read) every TICK_SECS for `secs`."""
    out: list[tuple[float, float]] = []
    t0 = time.perf_counter()
    prev = read(pid)
    while (now := time.perf_counter() - t0) < secs:
        time.sleep(TICK_SECS)
        cur = read(pid)
        out.append((now, cur - prev))
        prev = cur
    return out


def scans(tr: list[tuple[float, float]]) -> list[float]:
    """CPU ms of each scan in a trace: bursts of busy ticks, split at a quiet GAP_SECS."""
    bursts: list[float] = []
    cur, last = 0.0, None
    for t, ms in tr:
        if ms < BUSY_MS:
            continue
        if last is not None and t - last > GAP_SECS:
            bursts.append(cur)
            cur = 0.0
        cur += ms
        last = t
    if cur:
        bursts.append(cur)
    return [b for b in bursts if b >= SCAN_MIN_MS]


def window(tr: list[tuple[float, float]]) -> Json:
    """One /events window: `raw_pct` as read, `scan_ms` per scan, and `pct`, the window with
    every scan at the cheapest one's cost (raw_pct when it holds no scan)."""
    secs = tr[-1][0] if tr else 0.0
    total = sum(ms for _, ms in tr)
    found = scans(tr)
    raw = 100 * total / (secs * 1000) if secs else 0.0
    if not found:
        return {"pct": raw, "raw_pct": raw, "scan_ms": []}
    rest = total - sum(found)
    pct = 100 * (rest + min(found) * len(found)) / (secs * 1000)
    return {"pct": pct, "raw_pct": raw, "scan_ms": [round(s, 1) for s in found]}


# CPU (ms) of one quiet tick of a listening server: 40 ms over a recorded 300 s window.
IDLE_TICK_MS = 0.0013


def fake(
    scan_ms: list[float], secs: float = 240.0, every: float = 30.0
) -> list[tuple[float, float]]:
    """A trace of `secs` with quiet ticks and one scan per `every` seconds, each spread over
    20 ms ticks: what a listening server reads."""
    tr, t, k = [], 0.0, 0
    starts = [every * (i + 1) - 1 for i in range(len(scan_ms))]
    left = 0.0
    while t < secs:
        t = round(t + TICK_SECS, 4)
        if k < len(starts) and t >= starts[k] and not left:
            left, k = scan_ms[k], k + 1
        ms = min(left, 20.0) if left else IDLE_TICK_MS
        left = max(left - ms, 0.0) if left else 0.0
        tr.append((t, ms))
    return tr


def self_test() -> None:
    """Scans are found in a trace, a window without one keeps its reading, and on equal
    binaries whose scans landed on different cores the window rule passes where the old one
    refused, while a binary whose every scan costs 30% more is still refused."""
    rg = importlib.import_module("bench-regress-lib")

    def fail(msg: str) -> None:
        sys.exit(f"bench-scan self-test failed: {msg}")

    got = scans(fake([150, 280, 140]))
    if [round(s) for s in got] != [150, 280, 140]:
        fail(f"three scans read {got}")
    heartbeat = [(i * TICK_SECS, IDLE_TICK_MS) for i in range(1, 1000)] + [(10.0, 2.0)]
    w = window(heartbeat)
    if w["scan_ms"] or w["pct"] != w["raw_pct"]:
        fail(f"a window with only a heartbeat changed its reading: {w}")

    # Per-scan CPU (ms) recorded on the control repository for v0.2.2 and a candidate with the
    # same scan code, interleaved, eight scans per 240 s window. The bench drew three 60 s
    # windows of two scans each from such runs and refused the candidate.
    v022 = [
        [162, 188, 168, 154, 145, 142, 297, 131],
        [157, 152, 160, 178, 154, 132, 194, 142],
        [144, 139, 282, 188, 157, 175, 297, 254],
    ]
    cand = [
        [143, 248, 140, 137, 238, 297, 272, 142],
        [167, 320, 153, 147, 165, 153, 287, 146],
        [141, 290, 168, 146, 131, 147, 246, 152],
    ]

    def judged(rounds: list[list[int]], key: str, secs: float) -> tuple[float, float]:
        per = [window(fake([float(s) for s in r], secs))[key] for r in rounds]
        return statistics.median(per), max(per) - min(per)

    def refused(old: tuple[float, float], new: tuple[float, float]) -> bool:
        return new[0] - old[0] > rg.band("pct", old[0], max(old[1], new[1]))

    # The old rule: three 60 s windows, as read. The second and fifth scans of each candidate
    # round landed on the slow cores.
    old_rule = refused(
        judged([r[:2] for r in v022], "raw_pct", 60), judged([r[:2] for r in cand], "raw_pct", 60)
    )
    if not old_rule:
        fail("the old rule passed the draw that refused the 0.2.3 candidate (no red case)")
    if refused(judged(v022, "pct", 240), judged(cand, "pct", 240)):
        fail("the scan rule refused equal binaries")
    dear = [[round(s * 1.3) for s in r] for r in v022]
    if not refused(judged(v022, "pct", 240), judged(dear, "pct", 240)):
        fail("the scan rule passed a binary whose every scan costs 30% more")


if __name__ == "__main__":
    self_test()
    print("bench-scan self-test: ok")
