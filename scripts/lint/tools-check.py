#!/usr/bin/env python3
"""The shell linters of a local lint run are the ones CI pins, never whatever a host upgrade left.

The pins (version and digest) live in .github/actions/lint-tools/linux-pins.txt. The tool on
PATH, with the repo-local .tools/bin ahead of it, must report that version, else the run is
refused with both versions named: a newer shellcheck turns files no change touched red.

  python3 scripts/lint/tools-check.py            check shellcheck and shfmt, exit 1 on a difference
  python3 scripts/lint/tools-check.py --run      check, then run the shared lint, .tools/bin first
  python3 scripts/lint/tools-check.py --self-test  red and green cases, fake tool on PATH

`make lint-tools` installs the pinned binaries into .tools/bin on Linux, where the digests are
pinned. Elsewhere install the named version (brew install shellcheck@0.11.0 style, or the
release asset) into .tools/bin.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PINS = ".github/actions/lint-tools/linux-pins.txt"
TOOLS = {
    "shellcheck": (["--version"], re.compile(r"^version:\s*(\S+)", re.M)),
    "shfmt": (["--version"], re.compile(r"^v?(\d[\w.]*)\s*$", re.M)),
}


def pinned(root: Path) -> dict[str, str]:
    """Tool name to the version of its release url in the pins file."""
    out: dict[str, str] = {}
    for line in (root / PINS).read_text().splitlines():
        cols = line.split()
        if len(cols) != 4 or line.startswith("#"):
            continue
        for tool in TOOLS:
            m = re.search(rf"/{tool}[/_-]v?(\d+\.\d+\.\d+)", cols[3])
            if m and cols[1].startswith(tool):
                out[tool] = m.group(1)
    return out


def found(tool: str, path: str) -> str | None:
    """The version `tool` reports on `path`, None when it is missing or unreadable."""
    exe = None
    for d in path.split(os.pathsep):
        cand = Path(d, tool)
        if cand.is_file() and os.access(cand, os.X_OK):
            exe = str(cand)
            break
    if exe is None:
        return None
    args, rx = TOOLS[tool]
    p = subprocess.run([exe, *args], capture_output=True, text=True, check=False)
    m = rx.search(p.stdout)
    return m.group(1) if m else None


def problems(root: Path, path: str) -> list[str]:
    pins = pinned(root)
    bad = [f"no {t} pin in {PINS}" for t in TOOLS if t not in pins]
    for tool, want in pins.items():
        got = found(tool, path)
        if got is None:
            bad.append(f"{tool} {want} is not installed, run make lint-tools")
        elif got != want:
            bad.append(
                f"{tool} is {got} on PATH but CI pins {want}: a host upgrade must not decide"
                " the gate, run make lint-tools (installs into .tools/bin, which wins)"
            )
    return bad


def local_path(root: Path) -> str:
    return str(root / ".tools" / "bin") + os.pathsep + os.environ.get("PATH", "")


def self_test() -> int:
    fails = []
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / PINS).parent.mkdir(parents=True)
        (root / PINS).write_text(
            "x86_64 shellcheck.tar.xz aa https://h/koalaman/shellcheck/releases/download/"
            "v0.11.0/shellcheck-v0.11.0.linux.x86_64.tar.xz\n"
            "x86_64 shfmt bb https://h/mvdan/sh/releases/download/v3.14.1/"
            "shfmt_v3.14.1_linux_amd64\n"
        )
        if pinned(root) != {"shellcheck": "0.11.0", "shfmt": "3.14.1"}:
            fails.append(f"pins read as {pinned(root)}")

        def tool(d: Path, name: str, out: str) -> None:
            d.mkdir(parents=True, exist_ok=True)
            (d / name).write_text(f"#!/bin/sh\ncat <<'E'\n{out}\nE\n")
            (d / name).chmod(0o755)

        host, local = Path(tmp, "host"), root / ".tools" / "bin"
        tool(host, "shellcheck", "ShellCheck\nversion: 0.11.0")
        tool(host, "shfmt", "v3.14.1")
        if problems(root, str(host)):
            fails.append(f"matching tools refused: {problems(root, str(host))}")
        tool(host, "shellcheck", "ShellCheck\nversion: 0.12.0")
        got = " ".join(problems(root, str(host)))
        if "0.12.0" not in got or "0.11.0" not in got:
            fails.append(f"a newer shellcheck not refused with both versions: {got!r}")
        tool(host, "shfmt", "v3.15.0")
        if "shfmt is 3.15.0" not in " ".join(problems(root, str(host))):
            fails.append("a newer shfmt was not refused")
        # The class: any pinned tool that differs, or is gone, refuses. A repo-local pinned
        # copy ahead on PATH bypasses the host's newer one.
        if not problems(root, str(root / "nothing")):
            fails.append("a missing tool passed")
        tool(local, "shellcheck", "ShellCheck\nversion: 0.11.0")
        tool(local, "shfmt", "v3.14.1")
        if problems(root, f"{local}{os.pathsep}{host}"):
            fails.append("the repo-local pinned tools did not win over the host's")
    for f in fails:
        print(f"tools-check self-test: {f}", file=sys.stderr)
    print("tools-check self-test: " + ("FAIL" if fails else "ok"))
    return 1 if fails else 0


def main(argv: list[str]) -> int:
    if argv[1:] == ["--self-test"]:
        return self_test()
    path = local_path(ROOT)
    bad = problems(ROOT, path)
    for b in bad:
        print(f"tools-check: {b}", file=sys.stderr)
    if bad:
        return 1
    if argv[1:] == ["--run"]:
        env = {**os.environ, "PATH": path}
        return subprocess.run(
            ["bash", str(ROOT / "vendor/schwarzwald/kit/lint/run.sh")], cwd=ROOT, env=env
        ).returncode
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
