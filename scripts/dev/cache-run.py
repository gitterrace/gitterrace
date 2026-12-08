#!/usr/bin/env python3
"""Prune GitHub Actions caches, keeping the newest cache of every key prefix.

A cache key is `<prefix>-<version>` where the prefix ends at the last dash and is what
restore-keys match (apt-<list>-<os>-<hash>-). Deleting by hand once removed the last good
cache of a prefix and the next run started cold, so this is the only way to prune: the newest
cache per prefix always stays, whatever its age, and so does any key that has no prefix.

  python3 scripts/dev/cache-run.py             dry run: print what would go
  python3 scripts/dev/cache-run.py --apply     delete it with `gh cache delete`
  python3 scripts/dev/cache-run.py --json F    read the list from F (gh cache list --json
                                                 id,key,createdAt) instead of asking gh
  python3 scripts/dev/cache-run.py --self-test red and green cases on fixture JSON
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any


def prefix(key: str) -> str | None:
    """The restore-keys prefix of a key, None for a key with no dash to cut at."""
    head, sep, _ = key.rpartition("-")
    return head + sep if sep and head else None


def doomed(caches: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """The caches to delete: every one but the newest of its prefix.

    Ties on createdAt (ISO timestamps sort as text) keep the larger id, so a rerun picks the
    same survivor. An entry without a key, id or createdAt is never deleted.
    """
    newest: dict[str, dict[str, Any]] = {}
    groups: dict[str, list[dict[str, Any]]] = {}
    for c in caches:
        key, when = c.get("key"), c.get("createdAt")
        if not isinstance(key, str) or c.get("id") is None or not isinstance(when, str):
            continue
        pre = prefix(key)
        if pre is None:
            continue
        groups.setdefault(pre, []).append(c)
    for pre, rows in groups.items():
        newest[pre] = max(rows, key=lambda c: (c["createdAt"], int(c["id"])))
    return [c for rows in groups.values() for c in rows if c is not newest[prefix(c["key"]) or ""]]


def list_caches() -> list[dict[str, Any]]:
    p = subprocess.run(
        ["gh", "cache", "list", "--limit", "1000", "--json", "id,key,createdAt"],
        capture_output=True, text=True, check=False,
    )  # fmt: skip
    if p.returncode != 0:
        sys.exit(f"cache-prune: gh cache list failed: {p.stderr.strip()}")
    return json.loads(p.stdout)


def self_test() -> int:
    fails = []

    def c(i: int, key: str, day: str) -> dict[str, Any]:
        return {"id": i, "key": key, "createdAt": f"2026-12-{day}T10:00:00Z"}

    old, mid, new = (c(1, "apt-a-ubuntu-h1-v1", "01"), c(2, "apt-a-ubuntu-h1-v2", "03"),
                     c(3, "apt-a-ubuntu-h1-v3", "05"))  # fmt: skip
    other_os = c(4, "apt-a-arm-h1-v1", "01")
    other_hash = c(5, "apt-a-ubuntu-h2-v1", "01")
    cases = [
        ("keeps the newest of a prefix", [old, new, mid], {1, 2}),
        ("order does not matter", [new, mid, old], {1, 2}),
        ("a lone cache is kept", [old], set()),
        ("other os and other hash are separate prefixes", [old, other_os, other_hash], set()),
        ("a key without a dash is kept", [c(6, "plain", "01"), c(7, "plain", "02")], set()),
        ("an entry missing its date is kept", [old, {"id": 9, "key": "apt-a-ubuntu-h1-v9"}], set()),
        ("a tie keeps the larger id", [c(10, "k-a-1", "02"), c(11, "k-a-2", "02")], {10}),
        ("nothing at all", [], set()),
    ]
    for name, caches, want in cases:
        got = {int(x["id"]) for x in doomed(caches)}
        if got != want:
            fails.append(f"{name}: want {sorted(want)}, got {sorted(got)}")
    # Whatever the input, the newest cache of every prefix survives: the class this guards.
    everything = [old, mid, new, other_os, other_hash]
    gone = {int(x["id"]) for x in doomed(everything)}
    for pre in {prefix(x["key"]) for x in everything}:
        rows = [x for x in everything if prefix(x["key"]) == pre]
        if all(int(x["id"]) in gone for x in rows):
            fails.append(f"every cache of {pre} would be deleted")
    # The CLI: a dry run deletes nothing, and says what it would.
    with tempfile.TemporaryDirectory() as tmp:
        f = Path(tmp, "caches.json")
        f.write_text(json.dumps([old, new]))
        p = subprocess.run(
            [sys.executable, __file__, "--json", str(f)], capture_output=True, text=True
        )
        if (
            p.returncode != 0
            or "would delete 1" not in p.stdout
            or "apt-a-ubuntu-h1-v1" not in p.stdout
        ):
            fails.append(f"dry run output: {p.stdout!r} {p.stderr!r}")
    for f_ in fails:
        print(f"cache-prune self-test: {f_}", file=sys.stderr)
    print("cache-prune self-test: " + ("FAIL" if fails else "ok"))
    return 1 if fails else 0


def main(argv: list[str]) -> int:
    if argv[1:] == ["--self-test"]:
        return self_test()
    apply = "--apply" in argv
    if "--json" in argv:
        caches = json.loads(Path(argv[argv.index("--json") + 1]).read_text())
    else:
        caches = list_caches()
    gone = doomed(caches)
    for c in gone:
        print(f"{'delete' if apply else 'would delete'} {c['id']} {c['key']} ({c['createdAt']})")
        if apply:
            p = subprocess.run(["gh", "cache", "delete", str(c["id"])], check=False)
            if p.returncode != 0:
                return 1
    print(f"cache-prune: {'deleted' if apply else 'would delete'} {len(gone)} of {len(caches)}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
