#!/usr/bin/env python3
"""Allowlists and counts only fall (stdlib only).

The product's registry, schwarzwald/config/ratchet.toml, declares every ratcheted allowlist (a
JSON file and a dotted path into it) and holds named counts. Against a base revision, an entry
that is new or a count that is higher fails. A ratchet the base registry declares must still be
declared: deleting a [[ratchet]] table would otherwise drop its allowlist from the check
unseen. A ratchet retired on purpose is named in the registry's `retired` list, with the reason
in a comment beside it, so the removal is reviewed like any other change. A new guard joins by
one entry, with no change to this script.

  ratchet-check.py [<repo>] --base REV    compare the working tree of <repo> (default .) with REV
  ratchet-check.py --self-test             prove growth and a dropped entry go red

An owner-approved raise is named in the environment, never in the registry:

  RATCHET_RAISE="<key>=<reason>[;<key>=<reason>]"

Only the named keys may grow (a raised count or a new entry; the key is the entry or count
name). An empty reason or a key no allowlist or count holds is refused. Every raise used prints
to stderr with its old value, new value and reason. An unnamed key that grows stays red.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

if sys.version_info < (3, 11):
    sys.exit("ratchet-check.py needs python 3.11 or newer (tomllib)")
import tomllib

REGISTRY = "schwarzwald/config/ratchet.toml"


def parse_raise(text: str) -> dict[str, str]:
    """RATCHET_RAISE as {key: reason}. An empty key or reason, or a repeated key, is refused."""
    out: dict[str, str] = {}
    for part in filter(None, (p.strip() for p in text.split(";"))):
        name, sep, reason = part.partition("=")
        name, reason = name.strip(), reason.strip()
        if not sep or not name or not reason:
            sys.exit(f"ratchet-check: RATCHET_RAISE needs <key>=<reason> with a reason, got {part!r}")
        if name in out:
            sys.exit(f"ratchet-check: RATCHET_RAISE names {name} twice")
        out[name] = reason
    return out


def parse_registry(text: str) -> dict[str, Any]:
    raw = tomllib.loads(text)
    unknown = set(raw) - {"ratchet", "counts", "retired"}
    if unknown:
        sys.exit(f"{REGISTRY}: unknown tables {sorted(unknown)}")
    return {"ratchet": raw.get("ratchet", []), "counts": raw.get("counts", {}),
            "retired": raw.get("retired", {}).get("entries", [])}


def dig(cfg: Any, dotted: str) -> Any:
    for part in dotted.split("."):
        cfg = cfg.get(part) if isinstance(cfg, dict) else None
    return cfg


def entries(value: Any) -> dict[str, int]:
    """An allowlist as {entry: allowed count}: a dict keeps its counts, a list counts 1 each."""
    if isinstance(value, dict):
        return {str(k): int(v) for k, v in value.items()}
    return {json.dumps(v, sort_keys=True): 1 for v in value or []}


def grown(before: dict[str, int], after: dict[str, int], label: str, new_ok: bool = False,
          raises: dict[str, str] | None = None, used: list[str] | None = None) -> list[str]:
    """An allowlist may not gain a key. A [counts] entry may join (new_ok), only a raised one fails.

    A key named in `raises` may grow; each such growth is appended to `used` for the loud report."""
    bad = []
    for k, n in sorted(after.items()):
        if k not in before:
            if new_ok:
                continue
            msg = f"{label}: gained {k}"
            old = "absent"
        elif n > before[k]:
            msg = f"{label}: raised {k} from {before[k]} to {n}"
            old = str(before[k])
        else:
            continue
        if raises and k in raises:
            if used is not None:
                used.append(f"RATCHET RAISE: {label} {k}: {old} -> {n}, reason: {raises[k]}")
        else:
            bad.append(msg)
    return bad


def key(r: dict[str, str]) -> str:
    return f"{r['file']} {r['path']}"


def dropped(old: dict[str, Any], new: dict[str, Any]) -> list[str]:
    """Ratchets of the base registry that the new one no longer declares, unless retired."""
    have = {key(r) for r in new["ratchet"]}
    retired = set(new["retired"])
    return [f"{REGISTRY}: the ratchet {k} was removed; name it in [retired] entries to retire it"
            for k in sorted({key(r) for r in old["ratchet"]} - have - retired)]


def at_base(root: Path, base: str, rel: str) -> str | None:
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    r = subprocess.run(["git", "-C", str(root), "show", f"{base}:{rel}"], capture_output=True, text=True, env=env)
    return r.stdout if r.returncode == 0 else None


def load(text: str | None, path: str) -> dict[str, int]:
    return entries(dig(json.loads(text), path)) if text else {}


def renames(root: Path, base: str) -> dict[str, str]:
    """Old path to new path for every rename between base and the working tree (R, any score)."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    r = subprocess.run(["git", "-C", str(root), "diff", "-M", "--name-status", "-z", base],
                       capture_output=True, text=True, env=env)
    parts = r.stdout.split("\0") if r.returncode == 0 else []
    out, i = {}, 0
    while i < len(parts) and parts[i]:
        if parts[i][0] in "RC":
            if parts[i][0] == "R":
                out[parts[i + 1]] = parts[i + 2]
            i += 3
        else:
            i += 2
    return out


def follow(before: dict[str, int], moved: dict[str, str]) -> dict[str, int]:
    """Carry the base's keys to their new paths. A target the base already holds takes the larger count."""
    out = {k: n for k, n in before.items() if k not in moved}
    for k, n in before.items():
        if k in moved:
            out[moved[k]] = max(n, out.get(moved[k], 0)) if moved[k] in before else n
    return out


def check(root: Path, base: str, raises: dict[str, str] | None = None, used: list[str] | None = None) -> list[str]:
    raises = raises or {}
    known_keys: set[str] = set()
    bad = _check(root, base, raises, used, known_keys)
    unknown = sorted(set(raises) - known_keys)
    if unknown:
        sys.exit(f"ratchet-check: RATCHET_RAISE names unknown key(s) {unknown}: no allowlist or count holds them")
    return bad


def _check(root: Path, base: str, raises: dict[str, str], used: list[str] | None, known_keys: set[str]) -> list[str]:
    reg = parse_registry((root / REGISTRY).read_text())
    old_text = at_base(root, base, REGISTRY)
    old = parse_registry(old_text) if old_text else {"ratchet": [], "counts": {}, "retired": []}
    known_keys.update(entries(reg["counts"]))
    bad = grown(entries(old["counts"]), entries(reg["counts"]), f"{REGISTRY} [counts]", new_ok=True, raises=raises, used=used)
    bad += dropped(old, reg)
    known = {key(r) for r in old["ratchet"]}
    moved = renames(root, base)
    for r in reg["ratchet"]:
        if key(r) not in known:
            continue
        before_text = at_base(root, base, r["file"])
        if before_text is None:
            continue
        now = load((root / r["file"]).read_text(), r["path"])
        known_keys.update(now)
        bad += grown(follow(load(before_text, r["path"]), moved), now, key(r), raises=raises, used=used)
    return bad


def rename_cases(root: Path, git: list[str], env: dict[str, str]) -> None:
    """Renamed keys carry their count: equal passes, raised fails, a new key fails."""
    def run(*args: str) -> None:
        subprocess.run([*git, *args], check=True, env=env)

    (root / REGISTRY).write_text('[[ratchet]]\nfile = "w.json"\npath = "a"\n')
    (root / "old").mkdir()
    for n in ("one", "two", "gone", "f"):
        (root / f"old/{n}.sh").write_text("".join(f"{n} line {i}\n" for i in range(40)))
    (root / "w.json").write_text(json.dumps({"a": {"old/one.sh": 3, "old/two.sh": 2, "old/gone.sh": 1, "old/f.sh": 1}}))
    run("add", "-A")
    run("commit", "-q", "-m", "w")
    base = "HEAD"

    def move(src: str, dst: str, edit: bool = False) -> None:
        (root / dst).parent.mkdir(exist_ok=True)
        (root / src).rename(root / dst)
        if edit:
            (root / dst).write_text("".join(f"{src[4:-3]} line {i}\n" for i in range(38)) + "edit\n")

    def put(a: dict[str, int]) -> None:
        (root / "w.json").write_text(json.dumps({"a": a}))
        run("add", "-A")

    move("old/one.sh", "new/one.sh")
    move("old/two.sh", "new/two.sh")
    (root / "old/gone.sh").unlink()
    move("old/f.sh", "new/f.sh", edit=True)
    put({"new/one.sh": 3, "new/two.sh": 2, "new/f.sh": 1})
    assert check(root, base) == [], "equal counts after renames, an edited rename and a delete are green"
    put({"new/one.sh": 4, "new/two.sh": 2, "new/f.sh": 1})
    assert check(root, base), "a rename with a raised count is red"
    put({"new/one.sh": 3, "new/two.sh": 2, "new/f.sh": 2})
    assert check(root, base), "a renamed and edited path with a raised count is red"
    put({"new/one.sh": 3, "new/two.sh": 2, "new/f.sh": 1, "other.sh": 1})
    assert check(root, base), "a new unrelated key beside renames is red"
    # a rename onto a key the base already holds keeps the target's own count
    assert follow({"a": 5, "b": 1}, {"a": "b"}) == {"b": 5}, "a rename onto an existing key takes the larger count"
    assert follow({"a": 5}, {"a": "b"}) == {"b": 5}, "a free target takes the count"


def raise_cases(root: Path, git: list[str], env: dict[str, str], reg_text: str) -> None:
    """RATCHET_RAISE: a named key may grow with a reason, anything else stays red or is refused."""
    (root / REGISTRY).write_text(reg_text)
    (root / "g.json").write_text(json.dumps({"a": {"x.rs": 2}}))
    for args in (["add", "-A"], ["commit", "-q", "-m", "r"]):
        subprocess.run([*git, *args], check=True, env=env)

    def refused(text: str, why: str) -> None:
        try:
            check(root, "HEAD", parse_raise(text), [])
        except SystemExit:
            return
        raise AssertionError(why)

    (root / "g.json").write_text(json.dumps({"a": {"x.rs": 9, "y.rs": 1}}))
    used: list[str] = []
    assert check(root, "HEAD", parse_raise("x.rs=owner ok"), used), "an unnamed key that grows stays red"
    assert any("y.rs" in b for b in check(root, "HEAD", parse_raise("x.rs=owner ok"), [])), "y.rs is still red"
    refused("x.rs=", "an empty reason is refused")
    refused("x.rs", "a missing reason is refused")
    refused("nope.rs=because", "an unknown key is refused")
    used = []
    assert check(root, "HEAD", parse_raise("x.rs=owner ok;y.rs=new file"), used) == [], "named keys with reasons pass"
    assert len(used) == 2 and "2 -> 9" in used[0] and "owner ok" in used[0], "each raise reports old, new, reason"
    (root / REGISTRY).write_text(reg_text.replace("supers = 5", "supers = 6"))
    (root / "g.json").write_text(json.dumps({"a": {"x.rs": 2}}))
    assert check(root, "HEAD", parse_raise("supers=approved"), []) == [], "a named count may be raised"
    assert check(root, "HEAD", {}, []), "the same raise without a name is red"


def self_test() -> None:
    old = {"a": {"x.rs": 2}, "o": {"b": ["p"]}}
    assert grown(load(json.dumps(old), "a"), load(json.dumps(old), "a"), "t") == []
    assert grown({"x": 2}, {"x": 1}, "t") == [], "a lower count passes"
    assert grown({"x": 2}, {}, "t") == [], "a removed allowlist entry passes"
    assert grown({"x": 2}, {"x": 3}, "t"), "a raised count fails"
    assert grown({"x": 2}, {"x": 2, "y": 1}, "t"), "a new key fails"
    assert grown({"x": 2}, {"x": 2, "y": 1}, "t", new_ok=True) == [], "a new count joins"
    assert grown({"x": 2}, {"x": 3}, "t", new_ok=True), "a raised count still fails"
    assert grown(load(json.dumps(old), "o.b"), load(json.dumps({"o": {"b": ["p", "q"]}}), "o.b"), "t")
    reg_text = '[[ratchet]]\nfile = "g.json"\npath = "a"\n\n[counts]\nsupers = 5\n'
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        (root / "schwarzwald/config").mkdir(parents=True)
        (root / "g.json").write_text(json.dumps({"a": {"x.rs": 2}}))
        (root / REGISTRY).write_text(reg_text)
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        git = ["git", "-C", d, "-c", "user.name=t", "-c", "user.email=t@example.invalid"]
        for args in (["init", "-q", "-b", "main"], ["add", "-A"], ["commit", "-q", "-m", "x"]):
            subprocess.run([*git, *args], check=True, env=env)
        assert check(root, "HEAD") == [], "a clean tree passes"
        (root / "g.json").write_text(json.dumps({"a": {"x.rs": 9}}))
        assert check(root, "HEAD"), "growing a registered list is red"
        (root / "g.json").write_text(json.dumps({"a": {"x.rs": 1}}))
        assert check(root, "HEAD") == [], "shrinking is green"
        (root / REGISTRY).write_text(reg_text.replace("supers = 5", "supers = 6"))
        assert check(root, "HEAD"), "a raised named count is red"
        (root / REGISTRY).write_text(reg_text + "fresh = 72\n")
        assert check(root, "HEAD") == [], "a new named count joins green"
        (root / "h.json").write_text(json.dumps({"a": {"y.rs": 1}}))
        subprocess.run([*git, "add", "h.json"], check=True, env=env)
        subprocess.run([*git, "commit", "-q", "-m", "h"], check=True, env=env)
        (root / "h.json").write_text(json.dumps({"a": {"y.rs": 1, "z.rs": 1}}))
        (root / REGISTRY).write_text(reg_text + '\n[[ratchet]]\nfile = "h.json"\npath = "a"\n')
        assert check(root, "HEAD") == [], "a new [[ratchet]] joins with its list as it stands"
        (root / "g.json").write_text(json.dumps({"a": {"x.rs": 9}}))
        (root / REGISTRY).write_text("[counts]\nsupers = 5\n")
        assert check(root, "HEAD"), "a deleted [[ratchet]] entry is red, its list cannot grow unseen"
        (root / REGISTRY).write_text('[retired]\nentries = ["g.json a"]\n\n[counts]\nsupers = 5\n')
        assert check(root, "HEAD") == [], "a ratchet named in [retired] is a reviewed removal"
        rename_cases(root, git, env)
        raise_cases(root, git, env, reg_text)
    print("ratchet-check self-test: ok")


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        self_test()
        return 0
    if "--base" not in argv:
        print("ratchet-check: --base REV is required", file=sys.stderr)
        return 2
    i = argv.index("--base")
    base, rest = argv[i + 1], argv[:i] + argv[i + 2:]
    root = Path(rest[0] if rest else ".").resolve()
    raises = parse_raise(os.environ.get("RATCHET_RAISE", ""))
    used: list[str] = []
    bad = check(root, base, raises, used)
    for u in used:
        print(f"!!! {u}", file=sys.stderr)
    for b in bad:
        print(b)
    if bad:
        print(f"ratchet-check: {len(bad)} ratchet(s) grew or went missing; fix the offender instead")
        return 1
    print("ratchet-check: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
