#!/usr/bin/env python3
"""Fail when a CI step that fetches from the network has no timeout of its own, or installs
Ubuntu packages around the apt cache.

A job's timeout-minutes is sized for its work. A step that downloads (apt, npm, pip, cargo
install, curl, playwright install) can stall on a slow mirror and take the whole budget: the
browser job once spent 27 of its 60 minutes in `playwright install-deps` at 50 KB/s and was cut
off with no failing check. A step of its own timeout-minutes bounds the stall and names it.

Covers every job step of .github/workflows/*.yml. A step that uses a local composite action
(./.github/actions/<name>) counts as fetching when one of that action's run steps does, since a
composite step cannot carry a timeout itself. A step with `# net-timeout: <reason>` on its
first line passes (a fetch some other bound already holds).

Apt, as one class: a bound alone still fails the run on a slow mirror, so every apt install
goes through .github/actions/apt (scripts/dev/apt-run.sh, a .deb cache plus a mirror retry).
Refused: `apt-get install`/`apt install` or Playwright's `install-deps` in a workflow step or
in any composite action but that one; a `list:` the apt-warm workflow does not warm (a cold
cache the gate then fills on a slow mirror); a list with no deploy/apt/<list>.txt.

  python3 scripts/lint/net-timeout-check.py              check the tree
  python3 scripts/lint/net-timeout-check.py --self-test  prove each case goes red
"""

from __future__ import annotations

import importlib
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
sys.dont_write_bytecode = True
wl = importlib.import_module("workflow-lib")
FETCH = re.compile(
    r"\bapt(?:-get)?\s+(?:-\S+\s+)*(?:install|update)\b"
    r"|\binstall-deps\b"
    r"|\bplaywright-core/cli\.js\s+install\b"
    r"|\bnpm\s+(?:ci|install)\b"
    r"|\bpip3?\s+install\b|/pip\"?\s+install\b"
    r"|\bcargo\s+b?install\b"
    r"|\bbrew\s+install\b"
    r"|\bcurl\b|\bwget\b"
    r"|\bmake\s+(?:-\S+\s+)*(?:browser-)?deps\b"
)
WAIVER = re.compile(r"#\s*net-timeout:\s*\S")
# A run that is only an expression (`run: ${{ matrix.x.run }}`) hides its command from this
# check; under a step named Install it is an installer, so it counts as fetching.
HIDDEN = re.compile(r"^\s*\$\{\{[^}]*\}\}\s*$")
INSTALL = re.compile(r"\binstall\b", re.I)
# Installing Ubuntu packages, which only the apt composite action (APT_ACTION) may do.
APT_INSTALL = re.compile(r"\bapt(?:-get)?\s+(?:-\S+\s+)*install\b|\binstall-deps\b(?!\s+--dry-run)")
APT_ACTION = "./.github/actions/apt"
WARM = ".github/workflows/apt-warm.yml"


def code_of(run: str) -> str:
    """A run script without its comment lines."""
    return "\n".join(x for x in run.splitlines() if not x.lstrip().startswith("#"))


def fetches(run: str) -> bool:
    """Whether a run script downloads, comment lines aside."""
    return bool(FETCH.search(code_of(run)))


def composite_fetches(root: Path) -> dict[str, str]:
    """Local action path (./.github/actions/x) -> the first fetching line of its run steps."""
    out: dict[str, str] = {}
    for f in sorted((root / ".github/actions").glob("*/action.y*ml")):
        for s in wl.steps(f.read_text()):
            run = s.get("run")
            if run and fetches(run):
                out[f"./{f.parent.relative_to(root).as_posix()}"] = run.strip().splitlines()[0]
                break
    return out


def problems(root: Path) -> list[str]:
    local = composite_fetches(root)
    bad: list[str] = []
    for wf in sorted((root / ".github/workflows").glob("*.y*ml")):
        for job, body in wl.jobs(wf.read_text()).items():
            for i, s in enumerate(wl.steps(body)):
                if "timeout-minutes" in s:
                    continue
                run, uses = s.get("run"), s.get("uses", "")
                if run is not None:
                    hidden = bool(HIDDEN.match(run)) and bool(INSTALL.search(s.get("name") or ""))
                    if not (fetches(run) or hidden) or WAIVER.search(run.splitlines()[0]):
                        continue
                    what = run.strip().splitlines()[0]
                elif uses in local:
                    what = f"{uses} ({local[uses]})"
                else:
                    continue
                name = s.get("name") or what
                bad.append(
                    f"{wf.relative_to(root)}: job {job} step {i + 1} ({name[:70]}) fetches "
                    "from the network without timeout-minutes of its own"
                )
    return bad


def budget_problems(root: Path) -> list[str]:
    """A job with no timeout-minutes (GitHub's default is 360) and a concurrency group that
    omits github.ref (a dispatch on one ref cancels the run on another)."""
    bad: list[str] = []
    for wf in sorted((root / ".github/workflows").glob("*.y*ml")):
        text = wf.read_text()
        rel = wf.relative_to(root)
        if "autogenerated by dist" in text[:200]:
            continue
        for m in re.finditer(r"^\s+group:\s*(.*)$", text, re.M):
            if "github.ref" not in m.group(1):
                bad.append(f"{rel}: concurrency group `{m.group(1)}` omits github.ref")
        for job, body in wl.jobs(text).items():
            if re.search(r"^    uses:", body, re.M):
                continue
            if not re.search(r"^    timeout-minutes:", body, re.M):
                bad.append(f"{rel}: job {job} has no timeout-minutes")
    return bad


def apt_problems(root: Path) -> list[str]:
    """Apt installs around the cache, lists the warm workflow skips, lists with no file."""
    bad: list[str] = []
    for f in sorted((root / ".github/actions").glob("*/action.y*ml")):
        if f"./{f.parent.relative_to(root).as_posix()}" == APT_ACTION:
            continue
        for s in wl.steps(f.read_text()):
            if APT_INSTALL.search(code_of(s.get("run", ""))):
                bad.append(f"{f.relative_to(root)}: installs apt packages; use {APT_ACTION}")
    used: dict[str, str] = {}
    warmed: set[str] = set()
    for wf in sorted((root / ".github/workflows").glob("*.y*ml")):
        text = wf.read_text()
        rel = wf.relative_to(root).as_posix()
        if rel == WARM:
            m = re.search(r"^\s+list:\s*\[([^\]]*)\]", text, re.M)
            warmed = {x.strip() for x in m.group(1).split(",")} if m else set()
        for job, body in wl.jobs(text).items():
            for i, s in enumerate(wl.steps(body)):
                if APT_INSTALL.search(code_of(s.get("run", ""))):
                    bad.append(
                        f"{rel}: job {job} step {i + 1} installs apt packages itself; use "
                        f"{APT_ACTION} with a list in deploy/apt/"
                    )
                if s.get("uses") == APT_ACTION:
                    m = re.search(r"^list:\s*(\S+)", s.get("with", ""), re.M)
                    name = m.group(1).strip("'\"") if m else ""
                    if name and not name.startswith("${{"):
                        used[name] = f"{rel}: job {job} step {i + 1}"
    for name, where in sorted(used.items()):
        if name not in warmed:
            bad.append(f"{where} installs list {name}, which {WARM} does not warm")
        if name != "browser" and not (root / f"deploy/apt/{name}.txt").is_file():
            bad.append(f"{where} names list {name}, and deploy/apt/{name}.txt is missing")
    return bad


def self_test() -> int:
    ok = True

    def tree(workflow: str, action: str = "", warm: str = "", lists: tuple[str, ...] = ()) -> Path:
        d = Path(tempfile.mkdtemp(prefix="net-timeout-"))
        (d / ".github/workflows").mkdir(parents=True)
        (d / ".github/workflows/ci.yml").write_text(workflow)
        if action:
            (d / ".github/actions/tools").mkdir(parents=True)
            (d / ".github/actions/tools/action.yml").write_text(action)
        if warm:
            (d / WARM).write_text(warm)
        (d / "deploy/apt").mkdir(parents=True)
        for name in lists:
            (d / f"deploy/apt/{name}.txt").write_text("pkg\n")
        return d

    def job(*steps: str) -> str:
        return "on: push\njobs:\n  j:\n    runs-on: ubuntu-latest\n    steps:\n" + "".join(
            f"      - {s}\n" for s in steps
        )

    composite = (
        "runs:\n  using: composite\n  steps:\n    - shell: bash\n      run: cargo install x\n"
    )
    cases = [
        (
            "apt without a timeout",
            job("run: sudo apt-get update -q && sudo apt-get install -y x"),
            "",
            1,
        ),
        (
            "playwright install-deps without a timeout",
            job("run: sudo node node_modules/playwright-core/cli.js install-deps webkit"),
            "",
            1,
        ),
        ("make browser-deps without a timeout", job("run: make browser-deps"), "", 1),
        (
            "curl in a multi-line run",
            job("run: |\n          set -e\n          curl -fsSL -o a b"),
            "",
            1,
        ),
        (
            "a local composite action that installs",
            job("uses: ./.github/actions/tools"),
            composite,
            1,
        ),
        ("each fetching step counts", job("run: npm ci", "run: pip install ruff"), "", 2),
        (
            "a fetch with its own timeout passes",
            job("run: make browser-deps\n        timeout-minutes: 5"),
            "",
            0,
        ),
        ("a step that fetches nothing passes", job("run: cargo build --release"), "", 0),
        (
            "a fetch only in a comment passes",
            job("run: |\n          # curl is not run here\n          make test"),
            "",
            0,
        ),
        (
            "a waived fetch passes",
            job("run: |\n          # net-timeout: bounded by the job\n          curl x"),
            "",
            0,
        ),
        (
            "a composite action that fetches nothing passes",
            job("uses: ./.github/actions/tools"),
            composite.replace("cargo install x", "echo hi"),
            0,
        ),
        ("a marketplace action passes", job("uses: actions/cache@v4"), "", 0),
        (
            "an install step whose command is an expression",
            job("name: Install dist\n        run: ${{ matrix.install_dist.run }}"),
            "",
            1,
        ),
        (
            "an expression step that installs nothing passes",
            job("name: Build\n        run: ${{ matrix.build }}"),
            "",
            0,
        ),
    ]
    for name, wf, action, want in cases:
        got = len(problems(tree(wf, action)))
        if got != want:
            print(f"self-test FAIL: {name}: {got} finding(s), wanted {want}")
            ok = False
    apt = f"uses: {APT_ACTION}\n        timeout-minutes: 5\n        with:\n          list: mingw"
    warm = "jobs:\n  w:\n    strategy:\n      matrix:\n        list: [{}]\n"
    apt_cases = [
        (
            "apt-get install in a workflow step",
            job("run: sudo apt-get install -y x\n        timeout-minutes: 5"),
            "",
            warm.format(""),
            (),
            1,
        ),
        (
            "apt install in a workflow step",
            job("run: sudo apt install x\n        timeout-minutes: 5"),
            "",
            warm.format(""),
            (),
            1,
        ),
        (
            "playwright install-deps in a workflow step",
            job("run: npx playwright install-deps\n        timeout-minutes: 5"),
            "",
            warm.format(""),
            (),
            1,
        ),
        (
            "apt-get install in another composite action",
            job("run: echo"),
            composite.replace("cargo install x", "sudo apt-get install -y x"),
            warm.format(""),
            (),
            1,
        ),
        ("a list the warm workflow skips", job(apt), "", warm.format("browser"), ("mingw",), 1),
        ("a list with no file", job(apt), "", warm.format("mingw"), (), 1),
        (
            "a warmed list with its file passes",
            job(apt),
            "",
            warm.format("browser, mingw"),
            ("mingw",),
            0,
        ),
        (
            "install-deps --dry-run passes",
            job("run: node cli.js install-deps --dry-run x"),
            "",
            warm.format(""),
            (),
            0,
        ),
        (
            "an apt install named in a comment passes",
            job("run: |\n          # not apt-get install here\n          make"),
            "",
            warm.format(""),
            (),
            0,
        ),
    ]
    for name, wf, action, w, lists, want in apt_cases:
        got = len(apt_problems(tree(wf, action, w, lists)))
        if got != want:
            print(f"self-test FAIL: {name}: {got} finding(s), wanted {want}")
            ok = False
    one_job = "  j:\n    runs-on: ubuntu-latest\n{t}    steps:\n      - run: make\n"
    base = "on: push\n{c}jobs:\n" + one_job
    budget_cases = [
        ("a job with a timeout passes", base.format(c="", t="    timeout-minutes: 5\n"), 0),
        ("a job with no timeout fails", base.format(c="", t=""), 1),
        (
            "a group without github.ref fails",
            base.format(c="concurrency:\n  group: ci\n", t="    timeout-minutes: 5\n"),
            1,
        ),
        (
            "a group with github.ref passes",
            base.format(
                c="concurrency:\n  group: ci-${{ github.ref }}\n", t="    timeout-minutes: 5\n"
            ),
            0,
        ),
    ]
    for name, wf, want in budget_cases:
        got = len(budget_problems(tree(wf)))
        if got != want:
            print(f"self-test FAIL: {name}: {got} finding(s), wanted {want}")
            ok = False
    print("net-timeout-check self-test:", "ok" if ok else "FAILED")
    return 0 if ok else 1


def main(argv: list[str]) -> int:
    if argv == ["--self-test"]:
        return self_test()
    bad = problems(ROOT)
    apt = apt_problems(ROOT)
    budget = budget_problems(ROOT)
    for b in bad + apt + budget:
        print(f"FAIL {b}")
    if bad:
        print("Give the step `timeout-minutes:` (a stalled mirror then fails fast and is named).")
    if apt:
        print(
            f"Install apt packages with {APT_ACTION} and a list in deploy/apt/, warmed by {WARM}."
        )
    if budget:
        print("Give every job `timeout-minutes:` and key each concurrency group on github.ref.")
    return 1 if bad or apt or budget else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
