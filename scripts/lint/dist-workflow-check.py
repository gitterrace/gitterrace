#!/usr/bin/env python3
"""release.yml is what [workspace.metadata.dist] in Cargo.toml asks for.

dist generates release.yml, but this repository hand-edits it (allow-dirty = ["ci"]), so the
file and the config drift without any tool noticing. Three catches, each seen in a release:
1. A tool the config enables (cargo-auditable, cargo-cyclonedx) has an install step in the
   workflow. Without it every build-local-artifacts job fails (v0.2.3).
2. A job the config names exists: a homebrew installer has the publish-homebrew-formula job,
   each `./x` in local-artifacts-jobs, global-artifacts-jobs and publish-jobs has a
   custom-... job that calls a workflow file that exists.
3. Every key under [workspace.metadata.dist] is one dist 0.34 reads. An unknown key is
   silently ignored (extra-files left THIRD-PARTY-NOTICES out of every archive), and each
   `include` file exists.

The target matrix is computed by `dist plan` at run time, so a target needs no entry here.
Reads TOML and the workflow text only: no dist, no cargo.

  python3 scripts/lint/dist-workflow-check.py [--repo DIR] [--workflow FILE]
  python3 scripts/lint/dist-workflow-check.py --self-test
"""

from __future__ import annotations

import argparse
import re
import sys
import tempfile
from pathlib import Path
from typing import Any

import tomllib

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ".github/workflows/release.yml"
# Booleans that turn a build tool on, and the install a workflow must hold for it.
TOOLS = ("cargo-auditable", "cargo-cyclonedx")
# The keys dist 0.34 reads from [workspace.metadata.dist] (its config schema).
KEYS = {
    "allow-dirty",
    "cargo-auditable",
    "cargo-cyclonedx",
    "cargo-dist-version",
    "checksum",
    "ci",
    "global-artifacts-jobs",
    "github-attestations",
    "github-custom-job-permissions",
    "github-custom-runners",
    "include",
    "installers",
    "local-artifacts-jobs",
    "pr-run-mode",
    "publish-jobs",
    "tap",
    "targets",
    "unix-archive",
    "windows-archive",
    "hosting",
    "install-path",
    "dispatch-releases",
    "fail-fast",
    "install-updater",
    "msvc-crt-static",
    "precise-builds",
    "publish-prereleases",
    "release-branch",
    "ssldotcom-windows-sign",
    "github-build-setup",
    "github-releases-repo",
    "github-releases-submodule-path",
    "merge-tasks",
    "package-libraries",
    "binaries",
    "cache-builds",
    "create-release",
    "formula",
    "min-glibc-version",
    "musl-libc",
    "npm-scope",
    "pinned-rust-toolchain",
    "plan-jobs",
    "build-local-artifacts",
    "default-features",
    "features",
    "all-features",
    "display",
    "display-name",
    "dependencies",
    "system-dependencies",
    "bin-aliases",
    "auto-includes",
    "source-tarball",
    "tag-namespace",
    "github-action-commits",
    "github-attestations-phase",
    "github-attestations-filters",
    "github-release",
    "extra-artifacts",
    "build-command",
}


def problems(cargo: dict[str, Any], workflow: str, root: Path) -> list[str]:
    dist = cargo.get("workspace", {}).get("metadata", {}).get("dist")
    if dist is None:
        return ["Cargo.toml has no [workspace.metadata.dist]"]
    out = []
    for tool in TOOLS:
        if dist.get(tool) is True and not re.search(
            rf"^\s*(- name: Install {tool}\b|run:.*(cargo install {tool}\b|{tool}-installer))",
            workflow,
            re.M,
        ):
            out.append(f"dist enables {tool}, release.yml has no step that installs it")
    if "homebrew" in dist.get("installers", []) and "publish-homebrew-formula:" not in workflow:
        out.append("the homebrew installer has no publish-homebrew-formula job in release.yml")
    for key in ("local-artifacts-jobs", "global-artifacts-jobs", "publish-jobs"):
        for job in dist.get(key, []):
            if not job.startswith("./"):
                continue
            name = job[2:]
            if not re.search(rf"^  custom-{re.escape(name)}:", workflow, re.M):
                out.append(f"{key} lists {job}, release.yml has no custom-{name} job")
            if not (root / ".github/workflows" / f"{name}.yml").is_file():
                out.append(f"{key} lists {job}, .github/workflows/{name}.yml is missing")
            elif f"./.github/workflows/{name}.yml" not in workflow:
                out.append(f"release.yml never calls .github/workflows/{name}.yml ({key})")
    for key in sorted(set(dist) - KEYS):
        out.append(f"[workspace.metadata.dist] {key} is not a key dist reads, it is ignored")
    out += [
        f"include {f} does not exist" for f in dist.get("include", []) if not (root / f).exists()
    ]
    return out


def check(root: Path, workflow: Path | None = None) -> list[str]:
    cargo = tomllib.loads((root / "Cargo.toml").read_text())
    wf = workflow or root / WORKFLOW
    return problems(cargo, wf.read_text(), root)


def self_test() -> int:
    fails = []

    def want(name: str, got: list[str], needle: str | None) -> None:
        if (needle is None) != (not got) or (needle and not any(needle in g for g in got)):
            fails.append(f"{name}: wanted {needle or 'pass'}, got {got}")

    cargo = (ROOT / "Cargo.toml").read_text()
    want("the current release.yml", check(ROOT), None)
    wf = (ROOT / WORKFLOW).read_text()
    cut = re.sub(
        r"      - name: Install cargo-auditable\n(?:        .*\n|\n)*?"
        r"(?=      - name:|      - id:)",
        "",
        wf,
    )
    if cut == wf:
        fails.append("the self-test could not drop the auditable install step")
    with tempfile.TemporaryDirectory() as d:
        t = Path(d)
        (t / "wf.yml").write_text(cut)
        want("no auditable install step", check(ROOT, t / "wf.yml"), "cargo-auditable")
        (t / "wf.yml").write_text(re.sub(r"cyclonedx", "cyclonedy", wf))
        want("no cyclonedx install step", check(ROOT, t / "wf.yml"), "cargo-cyclonedx")
        (t / "wf.yml").write_text(wf.replace("publish-homebrew-formula:", "publish-x:"))
        want("no homebrew job", check(ROOT, t / "wf.yml"), "homebrew")
        (t / "wf.yml").write_text(wf.replace("custom-release-mcpb:", "custom-other:"))
        want("a custom job gone", check(ROOT, t / "wf.yml"), "custom-release-mcpb")
        bad = cargo.replace("include = [", "extra-files = [", 1)
        want("an unknown key", problems(tomllib.loads(bad), wf, ROOT), "extra-files")
    for f in fails:
        print(f"dist-workflow-check self-test: {f}", file=sys.stderr)
    if not fails:
        print("dist-workflow-check self-test: ok")
    return 1 if fails else 0


def main() -> int:
    ap = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    ap.add_argument("--repo", type=Path, default=ROOT)
    ap.add_argument("--workflow", type=Path)
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    found = check(a.repo, a.workflow)
    for p in found:
        print(f"dist-workflow: {p}", file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
