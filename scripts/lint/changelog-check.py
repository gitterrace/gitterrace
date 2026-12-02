#!/usr/bin/env python3
"""The newest changelog section, before its tag exists, is what `make changelog` writes.

The shared CONV-CHANGELOG lint compares tagged sections only, so a hand edit to the section of
a release about to be tagged shows first in the release workflow, after the tag is pushed. This
check closes that window: when the top `## [x.y.z]` has no `v<x.y.z>` tag yet, it must equal
what the kit's changelog-gen.sh prints for x.y.z (git-cliff, dated by the version bump commit),
and the generated Unreleased block must sit above it, where `make changelog` and the tagged
releases keep it. The generator is asked, not git-cliff alone: git-cliff stamps an untagged
section with the clock, so a check made on any day after the bump would refuse the section the
generator wrote.

  python3 scripts/lint/changelog-check.py              check the tree
  python3 scripts/lint/changelog-check.py --self-test  prove it goes red on planted cases
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
FILE = ROOT / "CHANGELOG.md"
GEN = ROOT / "vendor/schwarzwald/kit/tools/changelog-gen.sh"
MARKER = "<!-- BEGIN GENERATED: unreleased -->"
HEAD = re.compile(r"^## \[(\d[^\]]*)\]", re.M)


def top(text: str) -> tuple[str | None, str]:
    """The newest version heading and its section, up to the next one."""
    parts = re.split(r"^(?=## \[)", text, flags=re.M)
    for part in parts:
        m = HEAD.match(part)
        if m:
            return m.group(1), part.strip()
    return None, ""


def problems(text: str, generated: str, version: str | None) -> list[str]:
    out = []
    if version is None:
        return out
    marker_at, section_at = text.find(MARKER), text.find(f"## [{version}]")
    if marker_at < 0 or marker_at > section_at:
        out.append(f"the Unreleased block is not above [{version}]")
    _, have = top(text)
    _, want = top(generated)
    if have != want:
        out.append(f"[{version}] differs from make changelog; run it, never edit the section")
    return out


def tagged(version: str) -> bool:
    ref = f"refs/tags/v{version}"
    return (
        subprocess.run(
            ["git", "-C", str(ROOT), "rev-parse", "-q", "--verify", ref],
            capture_output=True,
        ).returncode
        == 0
    )


def generated(version: str, root: Path = ROOT) -> str:
    """The section `make changelog` writes for `version`, from the kit's generator."""
    return subprocess.run(
        ["bash", str(GEN), "--repo", str(root), version, "--print"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout


def self_test() -> bool:
    sec = "## [0.2.0] - 2026-01-02\n\n### Fixed\n\n- a: b\n"
    good = f"# Changelog\n\n{MARKER}\n<!-- END -->\n\n{sec}\n## [0.1.0] - 2026-01-01\n"
    edited = good.replace("- a: b", "- a: c")
    moved = f"# Changelog\n\n{sec}{MARKER}\n<!-- END -->\n\n## [0.1.0] - 2026-01-01\n"
    return (
        not problems(good, sec, "0.2.0")
        and bool(problems(edited, sec, "0.2.0"))
        and bool(problems(moved, sec, "0.2.0"))
        and dated_by_the_bump()
    )


def dated_by_the_bump() -> bool:
    """A section written on the day of the bump still matches on a later day: the check reads
    the date the generator writes, the bump commit's, and not the clock."""
    if not shutil.which("git-cliff"):
        return True
    with tempfile.TemporaryDirectory() as d:
        repo = Path(d)
        env = {
            **os.environ,
            "GIT_CONFIG_GLOBAL": "/dev/null",
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "t",
            "GIT_AUTHOR_EMAIL": "t@t",
            "GIT_COMMITTER_NAME": "t",
            "GIT_COMMITTER_EMAIL": "t@t",
        }

        def git(*args: str, when: str = "2001-02-03T12:00:00Z") -> None:
            e = {**env, "GIT_AUTHOR_DATE": when, "GIT_COMMITTER_DATE": when}
            subprocess.run(["git", "-C", d, *args], env=e, check=True, capture_output=True)

        git("init", "-q", "-b", "main")
        for f in ("cliff.toml", "schwarzwald/config/lint.toml"):
            (repo / f).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / f, repo / f)
        (repo / "Cargo.toml").write_text('version = "0.1.0"\n')
        git("add", "-A")
        git("commit", "-qm", "feat: first")
        git("tag", "v0.1.0")
        (repo / "Cargo.toml").write_text('version = "0.2.0"\n')
        git("commit", "-qam", "chore(release): 0.2.0", when="2001-02-04T12:00:00Z")
        try:
            gen = generated("0.2.0", repo)
        except subprocess.CalledProcessError:
            return False
        _, sec = top(gen)
        return sec.startswith("## [0.2.0] - 2001-02-04")


def main(argv: list[str]) -> int:
    if argv[:1] == ["--self-test"]:
        ok = self_test()
        print("changelog-check self-test: " + ("ok" if ok else "FAILED"))
        return 0 if ok else 1
    text = FILE.read_text()
    version, _ = top(text)
    if version is None or tagged(version):
        print("changelog-check: no untagged release section, nothing to compare")
        return 0
    # git-cliff reads the release from the commits since the last tag: a copy without that
    # history (a fixture repository, a shallow clone) has nothing to compare against.
    if not any(tagged(v) for v in HEAD.findall(text) if v != version):
        print("changelog-check: no earlier release tag in this history, nothing to compare")
        return 0
    if not shutil.which("git-cliff"):
        print("FAIL changelog-check: git-cliff is not installed", file=sys.stderr)
        return 1
    gen = generated(version)
    bad = problems(text, gen, version)
    for b in bad:
        print(f"FAIL changelog-check: {b}", file=sys.stderr)
    if not bad:
        print(f"changelog-check: [{version}] is what make changelog writes, ready to tag")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
