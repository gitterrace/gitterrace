#!/usr/bin/env python3
"""Peak memory of the server and its index child for the benchmark harness. Imported, not run.

The index child of a small repository lives for tens of milliseconds, less than one poll of
/api/progress, so a peak read beside the progress poll either misses it or catches it by luck.
A watcher thread polls fast while the server starts, and on macOS reads the kernel's lifetime
peak (ri_lifetime_max_phys_footprint), so one read of a live child is its exact peak. Elsewhere
it samples the footprint, at the same fast rate.

A server that reports `index_peak_bytes` in /api/progress (the child read its own peak at its
end) is believed over the watcher: that number never depends on timing. See Watch.reported.
"""

from __future__ import annotations

import ctypes
import ctypes.util
import importlib
import sys
import threading
import time
from typing import Any

bl = importlib.import_module("bench-lib")

Json = dict[str, Any]

# Seconds between two reads. Under the lifetime of the shortest index child seen (about 60 ms).
POLL_SECS = 0.005
# proc_pid_rusage flavor 4 (rusage_info_v4): uint64 fields after a 16 byte uuid.
RUSAGE_V4, FIELD_FOOTPRINT, FIELD_LIFETIME_MAX = 4, 7, 28


class _RusageV4(ctypes.Structure):
    _fields_ = [("uuid", ctypes.c_uint8 * 16), ("v", ctypes.c_uint64 * 40)]


def _libproc() -> Any:
    if sys.platform != "darwin":
        return None
    path = ctypes.util.find_library("proc")
    return ctypes.CDLL(path) if path else None


LIBPROC = _libproc()


def footprint(pid: int) -> tuple[float, float] | None:
    """(now, lifetime peak) footprint of `pid` in MB, None when it is gone. Without libproc the
    peak is the current value, and the watcher keeps the max."""
    if LIBPROC is not None:
        r = _RusageV4()
        if LIBPROC.proc_pid_rusage(pid, RUSAGE_V4, ctypes.byref(r)) != 0:
            return None
        return r.v[FIELD_FOOTPRINT] / 2**20, r.v[FIELD_LIFETIME_MAX] / 2**20
    now = bl.footprint_mb(pid)
    return None if now is None else (now, now)


def children(pid: int) -> list[int]:
    if LIBPROC is not None:
        buf = (ctypes.c_int * 64)()
        n = LIBPROC.proc_listchildpids(pid, buf, ctypes.sizeof(buf))
        return [buf[i] for i in range(max(n, 0)) if buf[i] > 0]
    return bl.child_pids(pid)


def phase_at(offset: float, phases: list[Json]) -> str:
    """The server's index step that ran `offset` seconds into the index child, from the step
    table's durations in order. A dotted sub-step is part of its parent and is skipped."""
    t = 0.0
    top = [p for p in phases if "." not in p["name"]]
    for p in top:
        t += float(p["secs"])
        if offset <= t:
            return str(p["name"])
    return str(top[-1]["name"]) if top else "unknown"


class Watch:
    """Polls the server and its children every POLL_SECS until stop(). peak_server and
    peak_child are the largest footprints in MB, child_at the seconds into the child's life
    when its footprint read highest."""

    def __init__(self, pid: int) -> None:
        self.pid = pid
        self.peak_server = 0.0
        self.peak_child = 0.0
        self.child_at = 0.0
        self.child_now = 0.0
        self._born: dict[int, float] = {}
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._loop, daemon=True)
        self._thread.start()

    def _loop(self) -> None:
        while not self._stop.is_set():
            self.read()
            time.sleep(POLL_SECS)

    def read(self) -> None:
        if (s := footprint(self.pid)) is not None:
            self.peak_server = max(self.peak_server, s[1])
        now = time.perf_counter()
        for k in children(self.pid):
            born = self._born.setdefault(k, now)
            if (c := footprint(k)) is None:
                continue
            self.peak_child = max(self.peak_child, c[1])
            if c[0] > self.child_now:
                self.child_now, self.child_at = c[0], now - born

    def stop(self) -> None:
        self._stop.set()
        self._thread.join()
        self.read()

    def reported(self, body: Json) -> tuple[float, str]:
        """The index child's peak in MB and its kind: what it reported itself and the server
        passed on ("rss" or "hwm", index_peak_kind), else this watcher's sample ("sample").
        A 0, a malformed value or a missing kind is no report. Two kinds are no one measure.
        Keeps the result as peak_child, which phase_peaks charges."""
        v, kind = body.get("index_peak_bytes"), body.get("index_peak_kind")
        if isinstance(v, int) and not isinstance(v, bool) and v > 0 and isinstance(kind, str):
            self.peak_child = v / 2**20
            return self.peak_child, kind
        return self.peak_child, "sample"

    def phase_peaks(self, phases: list[Json]) -> dict[str, float]:
        """The child's peak charged to the server's step it was read in, the footprint column
        of the step table."""
        return {phase_at(self.child_at, phases): self.peak_child} if self.peak_child else {}


def self_test() -> None:
    """A child that lives a few milliseconds is caught with its peak, and a peak is charged to
    the step it ran in."""
    import subprocess

    def fail(msg: str) -> None:
        sys.exit(f"bench-mem self-test failed: {msg}")

    # Holds its peak for 30 ms, half the life of the index child of a small repository and a
    # seventh of the progress poll that missed it.
    code = "b = bytearray(64 << 20)\nfor i in range(0, len(b), 4096): b[i] = 1\n"
    code += "import time; time.sleep(0.03)"
    parent = subprocess.Popen(
        [
            sys.executable,
            "-c",
            f"import subprocess, sys; subprocess.run([sys.executable, '-c', {code!r}])",
        ]
    )
    w = Watch(parent.pid)
    parent.wait()
    w.stop()
    if w.peak_child < 60:
        fail(f"a short child of 64 MB read {w.peak_child:.0f} MB")
    # The reported peak wins over the sample, and a missing, null, zero or odd one falls back.
    sampled = w.peak_child
    rss = {"index_peak_bytes": 5 << 20, "index_peak_kind": "rss"}
    if w.reported(rss) != (5, "rss") or w.reported({**rss, "index_peak_kind": "hwm"})[1] != "hwm":
        fail("the reported child peak lost to the sample or lost its kind")
    for odd in ({"index_peak_bytes": None}, {"index_peak_bytes": 0}, {"index_peak_bytes": "9"}):
        w.peak_child = sampled
        if w.reported({**rss, **odd}) != (sampled, "sample") or w.reported({}) != (
            sampled,
            "sample",
        ):
            fail(f"{odd} did not fall back to the sample")
    w.peak_child = sampled
    if w.reported({"index_peak_bytes": 5 << 20}) != (sampled, "sample"):
        fail("a peak with no kind was believed")
    steps = [{"name": "a", "secs": 0.1}, {"name": "a.sub", "secs": 0.05}, {"name": "b", "secs": 1}]
    got = [phase_at(x, steps) for x in (0.05, 0.5, 9)]
    if got != ["a", "b", "b"] or phase_at(1, []) != "unknown":
        fail(f"phase_at read {got}")
    # A child read between two polls can be gone: its footprint is None, never a raise that
    # kills the watcher (Linux reads /proc/<pid>/smaps_rollup, which vanishes with it).
    gone = subprocess.Popen([sys.executable, "-c", "pass"])
    gone.wait()
    for read in (footprint, bl.footprint_mb):
        try:
            if read(gone.pid) is not None:
                fail(f"{read.__name__} of a gone process read a value")
        except OSError as e:
            fail(f"{read.__name__} of a gone process raised {e!r}")
    real = vars(bl)["Path"]
    try:
        # The race itself: the file is there when checked and gone when read.
        class Vanishing(type(real())):
            def exists(self, *a: object, **k: object) -> bool:
                return True

            def read_text(self, *a: object, **k: object) -> str:
                raise ProcessLookupError(3, "No such process", str(self))

        vars(bl)["Path"] = Vanishing
        try:
            if bl.footprint_mb(gone.pid) is not None:
                fail("a process gone between exists() and the read returned a value")
        except OSError as e:
            fail(f"a process gone between exists() and the read raised {e!r}")
    finally:
        vars(bl)["Path"] = real


if __name__ == "__main__":
    self_test()
    print("bench-mem self-test: ok")
