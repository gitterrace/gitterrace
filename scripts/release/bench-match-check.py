#!/usr/bin/env python3
"""Whether the binary a release ships is the one its bench measured. Run by release-gate.

It builds the release the way the release workflow does (repro-env.sh with the gate's
SOURCE_DATE_EPOCH, `cargo build --locked --profile dist`), then refuses unless the newest record
in tests/bench/results was measured on a binary built from a clean checkout of HEAD whose sha256
equals the new build's (bench-source-lib.py records both; the release stamp names no commit).
A bench of another commit (unless an ancestor with only inert paths changed since, as
bench-inert-lib.py rules, and the same hash), from a dirty checkout, of a binary built
another way (make build,
a different epoch or path remap) or a record without these fields is red. There is no
override: the remedy is a bench of this build.

Usage: bench-match-check.py [--bin PATH] | --self-test
  --bin PATH  check PATH instead of building (the build already ran)
Exit 0 on a match, 1 naming every mismatch.
"""

from __future__ import annotations

import hashlib
import importlib
import json
import os
import subprocess
import sys
import tempfile
from collections.abc import Callable
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
RESULTS = ROOT / "tests/bench/results"
REPRO_ENV = ROOT / "vendor/schwarzwald/kit/tools/repro-env.sh"
BUILD = "cargo build -q --locked --profile dist -p gitterrace"


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def newest(results: Path) -> tuple[str, dict[str, Any]]:
    """The newest run record, by its date and then its name, with its file name."""
    runs = sorted(results.glob("*.json"))
    if not runs:
        sys.exit(f"bench-match: no run record in {results}")
    recs = [(json.loads(p.read_text()).get("when", ""), p.name, p) for p in runs]
    _, name, path = max(recs, key=lambda r: (r[0], r[1]))
    return name, json.loads(path.read_text())


def mismatches(
    record: dict[str, Any], head: str, digest: str, inert: Callable[[str, str], bool] | None = None
) -> list[str]:
    """Every reason the record does not vouch for a build of `head` hashing to `digest`. A
    record of an ancestor counts when every path changed since is inert (bench-inert-lib) and
    the hash still matches: the hash proves the binary, the inert table proves the numbers."""
    m = record.get("machine", {})
    errs = []
    src = m.get("source_commit")
    if src != head and not (src and len(src) == 40 and inert and inert(src, head)):
        errs.append(f"benched commit {src or 'none'}, HEAD is {head}, not inert since")
    if m.get("source_dirty") is not False:
        errs.append("benched from a dirty checkout (or the record has no source_dirty)")
    if m.get("binary_sha256") != digest:
        errs.append(f"benched sha256 {m.get('binary_sha256') or 'none'}, this build {digest}")
    return errs


def inert_since(record: str, head: str) -> bool:
    sys.path.insert(0, str(ROOT / "scripts/bench"))
    ok, bad = importlib.import_module("bench-inert-lib").inert_since(record, head, ROOT)
    for p in bad:
        print(f"bench-match: not inert since {record[:12]}: {p}")
    return ok


def build() -> Path:
    epoch = os.environ.get("SOURCE_DATE_EPOCH")
    if not epoch:
        sys.exit("bench-match: SOURCE_DATE_EPOCH is unset, run through make release-gate")
    script = f'eval "$(bash {REPRO_ENV} --repo {ROOT} --epoch {epoch})" && {BUILD}'
    subprocess.run(["bash", "-c", script], cwd=ROOT, check=True)
    return Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "dist/git-terrace"


def self_test() -> None:
    def fail(msg: str) -> None:
        sys.exit(f"bench-match self-test failed: {msg}")

    head, digest = "1161f1d" + "0" * 33, "ab" * 32
    good = {"machine": {"source_commit": head, "source_dirty": False, "binary_sha256": digest}}
    if errs := mismatches(good, head, digest):
        fail(f"a matching record was refused: {errs}")
    # A release build's stamp names no commit: the stamp's fields never decide.
    if mismatches({"machine": {**good["machine"], "commit": None}}, head, digest):
        fail("a release stamp without a commit was refused")
    reds = {
        "another commit": {"source_commit": "2" * 40},
        "a short commit": {"source_commit": "1161f1d"},
        "no commit": {"source_commit": None},
        "a dirty checkout": {"source_dirty": True},
        "no dirty flag": {"source_dirty": None},
        "another binary": {"binary_sha256": "cd" * 32},
        "no hash": {"binary_sha256": None},
    }
    for label, patch in reds.items():
        if not mismatches({"machine": {**good["machine"], **patch}}, head, digest):
            fail(f"{label} passed")
    older = {"machine": {**good["machine"], "source_commit": "2" * 40}}
    if mismatches(older, head, digest, lambda a, b: True):
        fail("an ancestor with only inert changes since was refused")
    if not mismatches(older, head, digest, lambda a, b: False):
        fail("an ancestor with a non-inert change since passed")
    bad_hash = {"machine": {**older["machine"], "binary_sha256": "cd" * 32}}
    if not mismatches(bad_hash, head, digest, lambda a, b: True):
        fail("an inert ancestor with another binary passed")
    with tempfile.TemporaryDirectory() as d:
        for name, when in (
            ("2026-12-01-a.json", "2026-12-01"),
            ("2026-12-02-a.json", "2026-12-02"),
        ):
            rec = {"when": when, "machine": {"commit": name[8:10]}}
            Path(d, name).write_text(json.dumps(rec))
        if newest(Path(d))[0] != "2026-12-02-a.json":
            fail("an older record was taken as the newest")
        f = Path(d, "bin")
        f.write_bytes(b"x")
        if sha256(f) != hashlib.sha256(b"x").hexdigest():
            fail("the file hash is wrong")
    print("bench-match self-test: ok")


def main() -> int:
    args = sys.argv[1:]
    if args == ["--self-test"]:
        self_test()
        return 0
    if args and (args[0] != "--bin" or len(args) != 2):
        sys.exit(__doc__)
    binary = Path(args[1]) if args else build()
    head = subprocess.run(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, check=True, capture_output=True, text=True
    ).stdout.strip()
    digest = sha256(binary)
    name, record = newest(RESULTS)
    if errs := mismatches(record, head, digest, inert_since):
        print("\n".join(f"bench-match: {name}: {e}" for e in errs))
        return 1
    print(f"bench-match: {name} measured this build, sha256 {digest}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
