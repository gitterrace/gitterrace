#!/usr/bin/env python3
"""Prune stale cargo units under target/ by fingerprint liveness, and old dirs by age.

  target-prune.py [--days N] [--auto] [--dry-run] [--target DIR] [--also DIR ...] [--self-test]

Why: cargo never garbage-collects target/<profile>/deps, so every toolchain or
dependency bump leaves the old units behind and target/ grows without bound.

Signal, the idea of cargo-sweep (no code, no dependency): a unit is LIVE when
any file in its .fingerprint/<name>-<16hex> dir was accessed or modified
within --days. Cargo reads those files on every build that considers the unit,
so a reused but old artefact stays live, where a bare mtime cut would delete
it and force a rebuild. Entries in deps/, build/ and .fingerprint/ whose hash
is not live go. incremental/ has no fingerprint: a crate dir goes when nothing
in it changed within --days. Any other reader of target/ also refreshes atime,
which keeps too much, never too little.

Safety, two guards that both hold: a profile is pruned only while this tool holds its
.cargo-lock (cargo flocks it for the whole build, a held lock is reported busy and left alone),
and nothing in target/ is touched while pgrep sees a cargo or rustc process. A symlinked dir is
never followed.

--also DIR (repeatable) prunes the children of DIR by age: a child goes when nothing in it changed
within --days. The newest child is always kept, and so is any child a running process names in
its command line. For build output with no fingerprint (Xcode DerivedData, a runs dir). It is not
gated by cargo, since it never touches target/.

--target DIR is the cargo target dir (default $CARGO_TARGET_DIR, else ./target). --auto runs at
most once a day, silent, never fails, never under CI, stamp TARGET/.gc-stamp.

Layers. This is the cargo-unit layer: it keeps a target/ and trims the units inside it. The
whole-dir layer is the kit's sweep tool, which removes a whole stale target/ or scratch run by
age and process use. Use this on a target in daily use, that one on the leavings of a finished
lane. They share no code on purpose: the sweep never opens a target, this never removes one.
"""

from __future__ import annotations

import argparse
import contextlib
import fcntl
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable
from pathlib import Path

HASH = re.compile(r"^(?:.*-)?([0-9a-f]{16})$")
DAY = 86400
# A process listing that does not answer (paused system daemons) must never hold a gate open.
PROBE_SECONDS = 10.0


def unit_hash(name: str) -> str | None:
    """The 16-hex hash in `<prefix>-<hash>[.<ext>...]`, as cargo names units."""
    m = HASH.match(name.split(".", 1)[0])
    return m.group(1) if m else None


def last_used(path: Path) -> float:
    """Newest of the dir's mtime and its files' atime and mtime.

    Not the dir's own atime: listing it here refreshes that, and every unit
    would read as live on the next pass.
    """
    try:
        best = path.stat().st_mtime
        children = list(path.iterdir())
    except OSError:
        return time.time()
    for p in children:
        try:
            st = p.stat()
        except OSError:
            continue
        best = max(best, st.st_atime, st.st_mtime)
    return best


def newest_mtime(path: Path) -> float:
    """Newest mtime anywhere in the tree. Errors read as now, so they keep."""
    try:
        best = path.lstat().st_mtime
        if path.is_dir() and not path.is_symlink():
            for root, dirs, files in os.walk(path):
                for n in dirs + files:
                    best = max(best, os.lstat(os.path.join(root, n)).st_mtime)
    except OSError:
        return time.time()
    return best


def size(path: Path) -> int:
    total = 0
    try:
        if not path.is_dir() or path.is_symlink():
            return path.lstat().st_size
        for root, _dirs, files in os.walk(path):
            for n in files:
                try:
                    total += os.lstat(os.path.join(root, n)).st_size
                except OSError:
                    continue
    except OSError:
        pass
    return total


class Tally:
    def __init__(self, dry_run: bool) -> None:
        self.dry_run = dry_run
        self.count = 0
        self.bytes = 0

    def remove(self, path: Path) -> None:
        self.count += 1
        self.bytes += size(path)
        if self.dry_run:
            return
        if path.is_dir() and not path.is_symlink():
            shutil.rmtree(path, ignore_errors=True)
        else:
            with contextlib.suppress(OSError):
                path.unlink()


def human(n: float) -> str:
    for unit in ("B", "KB", "MB", "GB"):
        if n < 1024 or unit == "GB":
            return f"{n:.1f} {unit}" if unit != "B" else f"{n} B"
        n /= 1024
    return f"{n} B"


def profiles(target: Path) -> list[Path]:
    """Every dir holding a .fingerprint: target/debug, target/<triple>/release, ..."""
    found: list[Path] = []
    for depth in ("*", "*/*"):
        for fp in target.glob(depth + "/.fingerprint"):
            found.append(fp.parent)
    return sorted(found)


def prune_profile(profile: Path, cutoff: float, tally: Tally) -> bool:
    """Prune one profile under its .cargo-lock. Returns False when cargo holds it."""
    try:
        # Held open across the prune, closed in the finally below, so not a with block.
        lock = open(profile / ".cargo-lock", "a+")  # noqa: SIM115
    except OSError:
        return False
    try:
        try:
            fcntl.flock(lock.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            return False
        live: set[str] = set()
        stale: list[Path] = []
        for d in (profile / ".fingerprint").iterdir():
            h = unit_hash(d.name)
            if h is None:
                continue
            if last_used(d) >= cutoff:
                live.add(h)
            else:
                stale.append(d)
        for sub in ("deps", "build"):
            base = profile / sub
            if not base.is_dir():
                continue
            for entry in base.iterdir():
                h = unit_hash(entry.name)
                if h is not None and h not in live:
                    tally.remove(entry)
        for d in stale:
            tally.remove(d)
        inc = profile / "incremental"
        if inc.is_dir():
            for d in inc.iterdir():
                if d.is_dir() and newest_mtime(d) < cutoff:
                    tally.remove(d)
        return True
    finally:
        lock.close()


def probe(cmd: list[str]) -> subprocess.CompletedProcess[str] | None:
    """Runs a process query, None when it cannot start or does not answer in time."""
    try:
        return subprocess.run(
            cmd, capture_output=True, text=True, timeout=PROBE_SECONDS
        )
    except subprocess.TimeoutExpired:
        print(
            f"target-prune: {cmd[0]} gave no answer in {PROBE_SECONDS:g}s, nothing pruned",
            file=sys.stderr,
        )
        return None
    except OSError:
        return None


def cargo_quiet() -> bool:
    """No cargo or rustc process on the machine (pgrep exits 1 on no match). A pgrep that
    does not answer reads as busy, so the prune is skipped and the caller goes on."""
    for name in ("cargo", "rustc"):
        done = probe(["pgrep", "-x", name])
        rc = -1 if done is None else done.returncode
        if rc != 1:
            return False
    return True


def running_command_lines() -> str | None:
    """Every command line, None when ps does not answer."""
    done = probe(["ps", "-Ao", "command="])
    return None if done is None else done.stdout


def prune_also(
    root: Path,
    cutoff: float,
    tally: Tally,
    running: Callable[[], str | None] = running_command_lines,
) -> list[str]:
    """Children of root by age. Keeps the newest child and any a live process names."""
    if not root.is_dir() or root.is_symlink():
        return []
    kids = sorted(
        (d for d in root.iterdir() if not d.is_symlink()),
        key=newest_mtime,
        reverse=True,
    )
    live = running()
    if live is None:
        return [f"SKIP no process list, {root} not pruned"]
    lines: list[str] = []
    for d in kids[1:]:
        if newest_mtime(d) >= cutoff:
            continue
        if str(d) in live:
            lines.append(f"kept (running) {d}")
            continue
        tally.remove(d)
    return lines


def run(
    target: Path,
    days: float,
    dry_run: bool,
    quiet: Callable[[], bool] = cargo_quiet,
    also: list[Path] | None = None,
    running: Callable[[], str | None] = running_command_lines,
) -> str:
    cutoff = time.time() - days * DAY
    verb = "would remove" if dry_run else "removed"
    out: list[str] = []
    other = Tally(dry_run)
    for d in also or []:
        out += prune_also(d, cutoff, other, running)
    if also:
        out.append(
            f"{verb} {other.count} entries, {human(other.bytes)} from --also dirs"
        )
    if not quiet():
        return "\n".join([*out, "SKIP cargo or rustc is running, target/ not pruned"])
    tally = Tally(dry_run)
    busy: list[str] = []
    for p in profiles(target):
        if not prune_profile(p, cutoff, tally):
            busy.append(str(p.relative_to(target)))
    msg = (
        f"OK {verb} {tally.count} entries, {human(tally.bytes)} (unused for {days:g}d)"
    )
    if busy:
        msg += "\nbusy, left alone: " + " ".join(busy)
    return "\n".join([*out, msg])


def auto(
    target: Path,
    days: float,
    marker: Path,
    quiet: Callable[[], bool] = cargo_quiet,
    also: list[Path] | None = None,
) -> str | None:
    """At most once a day, stamped before the run so a crash cannot loop.

    Never in CI: actions/cache restores target/ with archived mtimes and no stamp, so
    every run would prune the cache it just restored and then save nothing new."""
    if os.environ.get("CI"):
        return None
    try:
        if time.time() - marker.stat().st_mtime < DAY:
            return None
    except OSError:
        pass
    if not quiet():
        return None
    marker.parent.mkdir(parents=True, exist_ok=True)
    marker.touch()
    return run(target, days, False, quiet=quiet, also=also)


def set_age(path: Path, days: float) -> None:
    t = time.time() - days * DAY
    os.utime(path, (t, t))


def self_test() -> int:
    fail: list[str] = []
    yes = lambda: True  # noqa: E731
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        target = root / "target"
        prof = target / "debug"
        old_h, new_h = "a" * 16, "b" * 16
        for sub in ("deps", "build", "incremental", ".fingerprint"):
            (prof / sub).mkdir(parents=True)
        (prof / ".cargo-lock").touch()

        def seed() -> None:
            for h, age in ((old_h, 9), (new_h, 0)):
                fp = prof / ".fingerprint" / f"crate-{h}"
                fp.mkdir(exist_ok=True)
                (fp / "lib-crate.json").write_text("{}")
                set_age(fp / "lib-crate.json", age)
                set_age(fp, age)
                # Both artefacts are old: only the fingerprint tells them apart.
                for f in (f"libcrate-{h}.rlib", f"crate-{h}.x.rcgu.o"):
                    (prof / "deps" / f).write_text("x")
                    set_age(prof / "deps" / f, 9)
                (prof / "build" / f"crate-{h}").mkdir(exist_ok=True)
            (prof / "deps" / "unhashed.d").write_text("x")
            set_age(prof / "deps" / "unhashed.d", 9)
            for name, age in (("old-1abc", 9), ("new-2abc", 0)):
                d = prof / "incremental" / name
                (d / "s-1").mkdir(parents=True, exist_ok=True)
                set_age(d / "s-1", age)
                set_age(d, age)

        def deps() -> list[str]:
            return sorted(p.name for p in (prof / "deps").iterdir())

        seed()
        run(target, 7, False, quiet=lambda: False)
        if f"libcrate-{old_h}.rlib" not in deps():
            fail.append("pruned while cargo was running (busy check ignored)")

        # The real pgrep guard: a process named `cargo` must read as not quiet. pgrep -x matches
        # the executable name, which exec -a (argv[0] only) does not change, so build a real
        # binary called cargo. A cc-built one is ad-hoc signed, so macOS does not kill it.
        cc = shutil.which("cc")
        if cc is None:
            print("skip: no cc, the real pgrep guard is not exercised")
        else:
            fake_dir = Path(tempfile.mkdtemp(prefix="fakecargo-"))
            try:
                src = fake_dir / "fake.c"
                src.write_text("#include <unistd.h>\nint main(){for(;;)pause();}\n")
                fake = fake_dir / "cargo"
                built = subprocess.run(
                    [cc, str(src), "-o", str(fake)], capture_output=True
                )
                if built.returncode != 0:
                    fail.append("could not compile the fake cargo, test invalid")
                else:
                    proc = subprocess.Popen([str(fake)])
                    try:
                        time.sleep(0.3)
                        listing = probe(["pgrep", "-x", "cargo"])
                        seen = [] if listing is None else listing.stdout.split()
                        if listing is None:
                            fail.append("pgrep gave no answer, test invalid")
                        elif proc.poll() is not None:
                            fail.append(
                                f"fake cargo died before the check (exit {proc.returncode}), test invalid"
                            )
                        elif str(proc.pid) not in seen:
                            # Another real cargo must never make this pass for the wrong reason.
                            fail.append(
                                "pgrep -x cargo does not find the fake's own pid, test invalid"
                            )
                        elif cargo_quiet():
                            fail.append(
                                "cargo_quiet said quiet while a process named cargo ran"
                            )
                    finally:
                        proc.kill()
                        proc.wait()
            finally:
                shutil.rmtree(fake_dir, ignore_errors=True)

        # A pgrep that hangs (paused system daemons) must read as busy within the probe
        # timeout, never block. Second defect caught: a ps that hangs in the --also path.
        hang_dir = Path(tempfile.mkdtemp(prefix="hangpgrep-"))
        global PROBE_SECONDS
        saved_path, saved_wait = os.environ.get("PATH", ""), PROBE_SECONDS
        try:
            for tool in ("pgrep", "ps"):
                (hang_dir / tool).write_text("#!/bin/sh\nexec sleep 5\n")
                (hang_dir / tool).chmod(0o755)
            os.environ["PATH"] = f"{hang_dir}{os.pathsep}{saved_path}"
            PROBE_SECONDS = 0.5
            began = time.monotonic()
            busy_read = not cargo_quiet()
            listed = running_command_lines()
            took = time.monotonic() - began
            if not busy_read:
                fail.append("a pgrep that gave no answer read as quiet")
            if listed is not None:
                fail.append("a ps that gave no answer still produced a process list")
            if took > 3:
                fail.append(f"a hanging pgrep or ps held the tool for {took:.1f}s")
            runs = hang_dir / "runs"
            for kid in ("a", "b"):
                (runs / kid).mkdir(parents=True)
                set_age(runs / kid, 9)
            prune_also(runs, time.time() - 7 * DAY, Tally(False))
            if sorted(p.name for p in runs.iterdir()) != ["a", "b"]:
                fail.append("--also pruned with no process list to tell what runs")
        finally:
            os.environ["PATH"] = saved_path
            PROBE_SECONDS = saved_wait
            shutil.rmtree(hang_dir, ignore_errors=True)

        with open(prof / ".cargo-lock") as held:
            fcntl.flock(held.fileno(), fcntl.LOCK_EX)
            out = run(target, 7, False, quiet=yes)
        if f"libcrate-{old_h}.rlib" not in deps():
            fail.append("pruned while another process held .cargo-lock")
        if "busy, left alone: debug" not in out:
            fail.append(f"a held lock was not reported busy: {out!r}")

        out = run(target, 7, True, quiet=yes)
        if f"libcrate-{old_h}.rlib" not in deps() or "would remove" not in out:
            fail.append("--dry-run deleted or did not report")

        run(target, 7, False, quiet=yes)
        got = deps()
        want = sorted(
            ["unhashed.d", f"libcrate-{new_h}.rlib", f"crate-{new_h}.x.rcgu.o"]
        )
        if got != want:
            fail.append(
                f"deps after prune {got}, want {want} (an old artefact of a live unit must stay)"
            )
        if (prof / "build" / f"crate-{old_h}").exists() or not (
            prof / "build" / f"crate-{new_h}"
        ).exists():
            fail.append("build/ not pruned by fingerprint hash")
        if (prof / ".fingerprint" / f"crate-{old_h}").exists():
            fail.append("stale .fingerprint dir kept")
        inc = sorted(p.name for p in (prof / "incremental").iterdir())
        if inc != ["new-2abc"]:
            fail.append(f"incremental after prune {inc}, want ['new-2abc']")
        if not (prof / ".fingerprint" / f"crate-{new_h}").exists():
            fail.append("live .fingerprint dir removed")

        # --also: by age, newest kept, a named (running) dir kept.
        outer = root / "outer"
        for name, age in (("new", 30), ("old", 60), ("live", 90)):
            (outer / name / "f").mkdir(parents=True)
            set_age(outer / name / "f", age)
            set_age(outer / name, age)
        (outer / "fresh").mkdir()
        live = lambda: f"{outer}/live/bin\n"  # noqa: E731
        out = run(target, 2, True, quiet=yes, also=[outer], running=live)
        if sorted(p.name for p in outer.iterdir()) != ["fresh", "live", "new", "old"]:
            fail.append("--dry-run removed an --also dir")
        if "kept (running)" not in out:
            fail.append("--also did not report the running dir it kept")
        run(target, 2, False, quiet=yes, also=[outer], running=live)
        left = sorted(p.name for p in outer.iterdir())
        if left != ["fresh", "live"]:
            fail.append(f"--also after prune {left}, want fresh, live")
        only = root / "only"
        (only / "a" / "f").mkdir(parents=True)
        set_age(only / "a" / "f", 90)
        set_age(only / "a", 90)
        prune_also(only, time.time() - 2 * DAY, Tally(False), running=lambda: "")
        if not (only / "a").exists():
            fail.append("--also removed the newest child")

        marker = root / "stamp"
        saved_ci = os.environ.pop("CI", None)
        seed()
        os.environ["CI"] = "1"
        out_ci = auto(target, 7, root / "ci-stamp", yes)
        if out_ci is not None or f"libcrate-{old_h}.rlib" not in deps():
            fail.append("--auto pruned the restored cache under CI=1")
        if (root / "ci-stamp").exists():
            fail.append("--auto stamped under CI=1")
        del os.environ["CI"]
        if auto(target, 7, marker, yes) is None or f"libcrate-{old_h}.rlib" in deps():
            fail.append("--auto did not prune on its first run of the day")
        seed()
        if auto(target, 7, marker, yes) is not None:
            fail.append("--auto ran twice within a day")
        if saved_ci is not None:
            os.environ["CI"] = saved_ci

    for f in fail:
        print("FAIL:", f)
    if not fail:
        print("target-prune self-test OK")
    return 1 if fail else 0


def main() -> int:
    ap = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    ap.add_argument("--days", type=float, default=7)
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--auto", action="store_true")
    ap.add_argument("--target", type=Path)
    ap.add_argument("--also", type=Path, action="append", default=[])
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    target = a.target or Path(os.environ.get("CARGO_TARGET_DIR") or "target")
    if a.auto:
        # --auto must never fail a gate, whatever goes wrong.
        with contextlib.suppress(Exception):
            auto(target, a.days, target / ".gc-stamp", also=a.also)
        return 0
    print(run(target, a.days, a.dry_run, also=a.also))
    return 0


if __name__ == "__main__":
    sys.exit(main())
