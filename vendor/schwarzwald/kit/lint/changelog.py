#!/usr/bin/env python3
"""CONV-CHANGELOG: the changelog is what git-cliff generates from the tagged history.

A hand-edited released line fails. Only released sections are compared. The Unreleased section
and a section for a version not tagged yet are left out, because `tools/changelog-gen.sh`
writes them just before the tag. Settings come from lint.toml `[changelog]`: `git_cliff` pins
the version ("" turns the check off), `file` and `tag_prefix` name the file and the tags.
A tagged section's date must be the committer date, in UTC, of the commit that set that version
(`tools/release-date.sh`), so a hand-edited date fails and a bump committed late in the evening
keeps its day. A pinned check fails when the file is missing, repeats a section, or git-cliff is absent or of
another version, because each of those reads like a pass otherwise.

  changelog.py [--repo DIR]
  changelog.py --self-test
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

sys.dont_write_bytecode = True  # the copy in a product stays equal to its manifest
sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))
import config  # noqa: E402
import pinned  # noqa: E402

RULE = "CONV-CHANGELOG"


def heading_versions(text: str) -> list[str]:
    return re.findall(r"^## \[(\d[^\]]*)\]", text, flags=re.M)


def sections(text: str, tags: set[str], prefix: str) -> dict[str, str]:
    """Map each `## [x.y.z]` heading that has a tag to its body, header and other sections out."""
    out: dict[str, str] = {}
    for part in re.split(r"^(?=## \[)", text, flags=re.M):
        m = re.match(r"## \[(\d[^\]]*)\]", part)
        if m and f"{prefix}{m.group(1)}" in tags:
            out[m.group(1)] = part.strip()
    return out


DATE = re.compile(r"^(## \[\d[^\]]*\]) - \d{4}-\d{2}-\d{2}", flags=re.M)


def heading_date(section: str) -> str:
    m = re.match(r"## \[\d[^\]]*\] - (\d{4}-\d{2}-\d{2})", section)
    return m.group(1) if m else ""


def diff(file_text: str, generated: str, known: set[str], prefix: str, name: str) -> list[str]:
    """The bodies and headings compared with the date left out: the date has its own check."""
    have, want = sections(file_text, known, prefix), sections(generated, known, prefix)
    have = {k: DATE.sub(r"\1", v, count=1) for k, v in have.items()}
    want = {k: DATE.sub(r"\1", v, count=1) for k, v in want.items()}
    return [
        f"{name} [{v}] differs from `git cliff` output; regenerate it, never edit it by hand"
        for v in sorted(set(have) | set(want))
        if have.get(v) != want.get(v)
    ]


def vkey(v: str) -> tuple:
    """Semver precedence: core numbers, then a release above any of its prereleases, then the
    dot-separated prerelease identifiers (numbers below words). Build metadata after `+` is ignored."""
    core, _, pre = v.split("+", 1)[0].partition("-")
    nums = tuple(int(x) for x in re.findall(r"\d+", core))
    ids = tuple((0, int(i), "") if i.isdigit() else (1, 0, i) for i in pre.split(".")) if pre else ()
    return (nums, 1 if not pre else 0, ids)


def dates(root: Path, text: str, known: set[str], prefix: str, name: str, since: str = "") -> list[str]:
    """One message per tagged section whose date is not its bump commit's committer date (UTC).
    Sections older than `since` shipped with the date they have and are not checked."""
    helper = Path(__file__).resolve().parent.parent / "tools/release-date.sh"
    out = []
    for v, body in sorted(sections(text, known, prefix).items()):
        if since and vkey(v) < vkey(since):
            continue
        r = subprocess.run(["bash", str(helper), "--repo", str(root), "--date", f"{prefix}{v}"],
                           capture_output=True, text=True)
        if r.returncode != 0:
            out.append(f"{name} [{v}]: cannot read the release date of {prefix}{v}: {r.stderr.strip()}")
            continue
        want, have = r.stdout.strip(), heading_date(body)
        if have != want:
            out.append(f"{name} [{v}] is dated {have or 'nothing'} but its bump commit's committer date (UTC) is "
                       f"{want}; set the heading to `## [{v}] - {want}` (tools/release-date.sh {prefix}{v} prints it), "
                       "never pick the date by hand")
    return out


HEADING = re.compile(r"^## \[(\d+\.\d+\.\d+[^\]\s]*)\] - (\d{4}-\d{2}-\d{2})$")


def structure(text: str, known: set[str], prefix: str, name: str, today: str, since: str = "") -> list[str]:
    """Format, future dates and headings against tags, none of which needs git-cliff.

    Every `## ` heading is `## [Unreleased]` or `## [X.Y.Z] - YYYY-MM-DD` with a real day that is
    not after `today` (UTC). Every heading has a tag, except the single newest version above all
    tags, the one the release step is about to tag. Every tag from `since` on has a heading.
    Headings run in strictly descending semver precedence and dates never rise down the file.
    A prerelease tag such as v1.0.0-rc.1 is a release of its own: it needs `## [1.0.0-rc.1]` and
    sorts below [1.0.0]. CRLF line ends are accepted. Anything after the date, such as
    `[YANKED]`, is refused: git-cliff never writes it, so the file could not be regenerated."""
    text = text.replace("\r\n", "\n")  # a CRLF file is the same file
    out, seen, dated = [], [], []
    for line in re.findall(r"^## .*$", text, flags=re.M):
        if line.rstrip() == "## [Unreleased]":
            continue
        m = HEADING.match(line)
        try:
            if m:
                datetime.strptime(m.group(2), "%Y-%m-%d")
        except ValueError:
            m = None
        if not m:
            out.append(f"{name}: heading `{line}` is not `## [X.Y.Z] - YYYY-MM-DD` with a real date")
            continue
        if seen and vkey(m.group(1)) >= vkey(seen[-1]):
            out.append(f"{name} [{m.group(1)}] is listed after [{seen[-1]}]; headings run from the highest version down")
        if dated and m.group(2) > dated[-1]:
            out.append(f"{name} [{m.group(1)}] is dated {m.group(2)}, later than the {dated[-1]} above it; dates never rise down the file")
        seen.append(m.group(1))
        dated.append(m.group(2))
        if m.group(2) > today:
            out.append(f"{name} [{m.group(1)}] is dated {m.group(2)}, after today ({today}); a release date is the publish day")
    tagged = {t[len(prefix):] for t in known}
    newest = max(seen, key=vkey, default="")
    for v in sorted(set(seen) - tagged, key=vkey):
        if not (v == newest and all(vkey(v) > vkey(t) for t in tagged)):
            out.append(f"{name} [{v}] has no tag {prefix}{v}; only the newest version above every tag may be unreleased")
    for v in sorted(tagged - set(seen), key=vkey):
        if not since or vkey(v) >= vkey(since):
            out.append(f"tag {prefix}{v} has no `## [{v}]` section in {name}")
    return out


def self_test() -> bool:
    order_dates = "# C\n\n## [0.1.0] - 2026-01-01\n\n- x\n\n## [0.0.5] - 2026-01-02\n\n- x\n"
    rc = "# C\n\n## [1.0.0] - 2026-01-02\n\n- x\n\n## [1.0.0-rc.1] - 2026-01-01\n\n- x\n"
    gen = "# Changelog\n\n## [0.1.0] - 2026-01-01\n\n### Added\n\n- A: b\n"
    t = {"v0.1.0"}
    ok = (
        not diff(gen, gen, t, "v", "C")
        and bool(diff(gen.replace("A: b", "A: c"), gen, t, "v", "C"))
        and not diff(gen + "\n## [Unreleased]\n- x\n", gen, t, "v", "C")
        and not diff(gen, gen.replace("2026-01-01", "2026-01-02"), t, "v", "C")
        and heading_date(gen.split("\n\n", 1)[1]) == "2026-01-01"
        and heading_versions(gen + gen) == ["0.1.0", "0.1.0"]
        and not structure(gen, t, "v", "C", "2026-01-01")
        and bool(structure(gen, t, "v", "C", "2025-12-31"))
        and bool(structure(gen.replace(" - 2026-01-01", ""), t, "v", "C", "2026-01-01"))
        and bool(structure(gen.replace("2026-01-01", "2026-02-30"), t, "v", "C", "2026-12-31"))
        and structure(gen.replace("0.1.0", "0.2.0"), t, "v", "C", "2026-01-01", "0.2.0") == []
        and structure(gen, set(), "v", "C", "2026-01-01") == []
        and bool(structure(gen, {"v0.1.0", "v0.0.9"}, "v", "C", "2026-01-01"))
        and vkey("0.10.0") > vkey("0.9.1") and vkey("0.2.2") < vkey("0.2.10")
        and vkey("1.0.0-rc.1") < vkey("1.0.0") and vkey("1.0.0-rc.2") < vkey("1.0.0-rc.10")
        and vkey("1.0.0-alpha") < vkey("1.0.0-alpha.1") < vkey("1.0.0-alpha.beta") < vkey("1.0.0-beta")
        and vkey("1.0.0-rc.1") > vkey("0.9.9") and vkey("1.0.0+b1") == vkey("1.0.0")
        and not structure(rc, {"v1.0.0-rc.1"}, "v", "C", "2026-01-02")
        and bool(structure(gen.replace("## [0.1.0]", "## [0.0.5] - 2025-12-01\n\n- x\n\n## [0.1.0]"), {"v0.1.0", "v0.0.5"}, "v", "C", "2026-01-01"))
        and bool(structure(order_dates, {"v0.1.0", "v0.0.5"}, "v", "C", "2026-01-01"))
        and not structure(order_dates.replace("2026-01-02", "2026-01-01"), {"v0.1.0", "v0.0.5"}, "v", "C", "2026-01-01")
        and not structure(gen.replace("\n", "\r\n"), t, "v", "C", "2026-01-01")
        and bool(structure(gen.replace("2026-01-01", "2026-01-01 [YANKED]"), t, "v", "C", "2026-01-01"))
    )
    if not ok:
        print(f"FAIL [{RULE}] self-test", file=sys.stderr)
    return ok


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        if not self_test():
            return 1
        print("changelog self-test ok")
        return 0
    root, _ = config.take_repo(argv)
    s = config.load(root)["changelog"]
    want, name, prefix = s["git_cliff"], s["file"], s["tag_prefix"]
    if not want:
        print(f"{RULE}: [changelog] git_cliff is empty, no changelog check")
        return 0
    if (why := config.shallow(root)):
        print(f"FAIL [{RULE}] {why}", file=sys.stderr)
        return 1
    path = root / name
    if not path.exists():
        print(f"FAIL [{RULE}] {name} is missing", file=sys.stderr)
        return 1
    text = path.read_text(encoding="utf-8").replace("\r\n", "\n")
    versions = heading_versions(text)
    dupes = sorted({v for v in versions if versions.count(v) > 1})
    if dupes:
        print(f"FAIL [{RULE}] {name} repeats the section(s): {', '.join(dupes)}", file=sys.stderr)
        return 1
    today = os.environ.get("CHANGELOG_TODAY") or datetime.now(timezone.utc).strftime("%Y-%m-%d")
    out = subprocess.run(
        ["git", "-C", str(root), "tag", "--list", f"{prefix}[0-9]*"], capture_output=True, text=True, check=True
    )
    known = set(out.stdout.split())
    shape = structure(text, known, prefix, name, today, s.get("dates_since", ""))
    if shape:
        for b in shape:
            print(f"FAIL [{RULE}] {b}", file=sys.stderr)
        return 1
    if not known:
        print(f"{RULE}: no release tags yet, nothing to compare")
        return 0
    try:  # mise's pinned binary before PATH's (lint/lib/pinned.py)
        cliff = pinned.tool("git-cliff", root)
    except pinned.PinError as e:
        print(f"FAIL [{RULE}] {e} (git-cliff {want} pinned in lint.toml)", file=sys.stderr)
        return 1
    have = subprocess.run([cliff, "--version"], capture_output=True, text=True).stdout.split()[-1:]
    if have != [want]:
        print(f"FAIL [{RULE}] git-cliff {' '.join(have)} found, {want} pinned in lint.toml", file=sys.stderr)
        return 1
    gen = subprocess.run([cliff], cwd=root, capture_output=True, check=True, text=True).stdout
    bad = diff(text, gen, known, prefix, name) + dates(root, text, known, prefix, name, s.get("dates_since", ""))
    for b in bad:
        print(f"FAIL [{RULE}] {b}", file=sys.stderr)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
