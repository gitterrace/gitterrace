#!/usr/bin/env python3
"""Re-run the cheap gates over a range of commits handed back without a build.

Work written without cargo needs one command that disagrees when its own diff breaks a
rule. This prints the changed files and the diffstat, picks the cargo-free gates the
touched file types need, runs each once, and reports PASS or FAIL per gate. With --range it
also fails a `test` commit that removes product lines (code above `#[cfg(test)]` in crates/),
and runs the commit-message step of land-check over the range. It does not replace
`scripts/land-check.sh`, which builds and tests; this is the gate before it.

  python3 scripts/lint/commits-check.py --range A..B   the commits to accept
  python3 scripts/lint/commits-check.py                the working tree against HEAD
  python3 scripts/lint/commits-check.py --self-test    prove a failing gate and a product
                                                       removal go red
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[2]
PY = sys.executable
Gate = tuple[str, list[str], tuple[str, ...]]


def lint_step(name: str) -> list[str]:
    """The shell command of a `[run] steps` entry of lint.toml, so the gate here is the one
    `make lint` runs and cannot drift from it."""
    text = (ROOT / "schwarzwald/config/lint.toml").read_text(encoding="utf-8")
    m = re.search(rf'"{re.escape(name)}\|[^|]*\|[^|]*\|([^"\\]*)"', text)
    return ["bash", "-c", m.group(1) if m else "echo no lint.toml step " + name + "; exit 1"]


# The binary a gate needs when its command is `bash -c ...`, for the skip note.
TOOLS = {"pyright": "npx", "tsc": "npm", "vale-rs": "vale", "vale-md": "vale"}
# Gates that never skip: a checkout without the tool fails, so a format error cannot land quietly.
REQUIRED = {"ruff-check": "ruff", "ruff-format": "ruff"}
RUFF_HINT = "install ruff (brew install ruff, or pipx install ruff) or put it in .tools/bin"
# (gate, command, the suffixes or path prefixes that select it; empty selects on any change)
GATES: list[Gate] = [
    ("lines", [PY, "vendor/schwarzwald/kit/lint/file-length.py", "--repo", "."], ()),
    ("names", [PY, "scripts/lint/names-check.py"], ()),
    ("text", [PY, "scripts/lint/text-check.py"], ()),
    ("stubs", [PY, "scripts/lint/stubs-check.py"], (".rs",)),
    ("tests-modules", [PY, "scripts/lint/tests-check.py"], (".rs",)),
    ("types", [PY, "scripts/lint/types-check.py"], (".rs", "scripts/guards/")),
    ("css-button", [PY, "scripts/lint/css-button-check.py"], (".css", ".html", ".js")),
    ("css-vw", [PY, "scripts/lint/css-vw-check.py"], (".css",)),
    (
        "theme",
        ["cargo", "xtask", "theme"],
        (
            ".css",
            "docs/brand/",
            "xtask/src/theme",
            "xtask/src/logo",
            "xtask/src/tagline",
            "vendor/schwarzwald/kit/",
        ),
    ),
    (
        "make-targets",
        [PY, "vendor/schwarzwald/kit/lint/make-targets.py", "--repo", "."],
        (".md", "Makefile"),
    ),
    (
        "actions-pin",
        [PY, "vendor/schwarzwald/kit/lint/actions-pin.py", "--repo", "."],
        (".github/",),
    ),
    ("docs-install", [PY, "scripts/lint/docs-install-check.py"], (".md",)),
    ("workflow-actions", [PY, "scripts/lint/workflow-actions-check.py"], (".github/",)),
    ("apt-sources", [PY, "scripts/lint/apt-sources-check.py"], (".github/", "scripts/lint/apt")),
    ("help-inert", [PY, "scripts/lint/help-inert-check.py"], ("scripts/",)),
    ("ruff-check", ["ruff", "check", "."], (".py",)),
    ("ruff-format", ["ruff", "format", "--check", "."], (".py",)),
    ("pyright", lint_step("pyright"), (".py", "pyrightconfig.json")),
    ("tsc", lint_step("tsc"), (".mjs", ".js", "jsconfig.json")),
    (
        "browser-sleeps",
        [PY, "scripts/lint/sleeps-check.py"],
        ("scripts/verify/browser/", "scripts/guards/browser-sleeps.json"),
    ),
    (
        "browser-all",
        [PY, "scripts/lint/browser-all-check.py"],
        ("scripts/verify/", "scripts/lint/browser-all-check.py"),
    ),
    (
        "lazy-ready",
        [PY, "scripts/lint/lazy-ready-check.py"],
        ("scripts/verify/", "scripts/lib/browser-lib.mjs", "crates/gitterrace-web/static/"),
    ),
    (
        "browser-click",
        [PY, "scripts/lint/browser-click-check.py"],
        (
            "scripts/verify/",
            "scripts/lint/browser-click-check.py",
            "scripts/lib/click-lib.mjs",
            "crates/gitterrace-web/static/",
            "crates/gitterrace-web/src/",
        ),
    ),
    (
        "browser-wait",
        [PY, "scripts/lint/browser-wait-check.py"],
        ("scripts/",),
    ),
    (
        "overlay-one-way",
        [PY, "scripts/lint/overlay-one-way-check.py"],
        ("crates/gitterrace-web/static/", "scripts/lint/overlay-one-way-check.py"),
    ),
    (
        "disk-room",
        [PY, "scripts/verify/disk-room-check.py", "--workflows"],
        (".github/", "scripts/verify/disk-room-check.py"),
    ),
    (
        "browser-gate",
        [PY, "scripts/lint/browser-gate-check.py"],
        (
            ".github/workflows/",
            "Makefile",
            "scripts/verify/browser/browser-check.mjs",
            "scripts/lint/browser-gate-check.py",
        ),
    ),
    (
        "net-timeout",
        [PY, "scripts/lint/net-timeout-check.py"],
        (
            ".github/",
            "scripts/lint/net-timeout-check.py",
            "scripts/lib/workflow-lib.py",
            "deploy/apt/",
        ),
    ),
    (
        "runner-env",
        [PY, "scripts/lint/runner-env-check.py"],
        (".github/", "scripts/lint/runner-env-check.py"),
    ),
    (
        "bench-inert",
        [PY, "scripts/lint/bench-inert-check.py", "--self-test"],
        ("scripts/bench/bench-inert-lib.py", "scripts/lint/bench-inert-check.py"),
    ),
    ("vale-rs", lint_step("vale-rs"), (".rs",)),
    (
        "vale-md",
        ["bash", "-c", "git ls-files -z -- '*.md' | xargs -0 vale --minAlertLevel=error"],
        (".md", ".vale.ini", "styles/"),
    ),
    # Every commit moves the untagged section (git-cliff writes it from the subjects), so the
    # check runs on any range, not only on one that touches CHANGELOG.md.
    ("changelog", [PY, "scripts/lint/changelog-check.py"], ()),
    ("ast-grep", ["ast-grep", "scan", "--error"], (".rs", ".js", ".py")),
    # The one build step here: cheap (only the testkit's test), and a common landing refusal.
    (
        "conventions",
        ["cargo", "test", "-q", "--locked", "-p", "gitterrace-testkit", "--test", "conventions"],
        (".rs",),
    ),
]
# Checks that need a build, so a range that touches .rs still has them to run afterwards.
CARGO_ONLY = ("clippy", "cargo test")
# Makefile lint scripts that are not a per-file-type gate here: run by their own target
# (the stubbed-PATH example actions, the tracked-files check, this script's own self-test).
CARGO_ONLY_LINTS = (
    "scripts/lint/actions-check.sh",
    "scripts/lint/tracked-check.py",
    "scripts/lint/commits-check.py",
    # The lint run itself (versions, then the shared run.sh), not a per-file gate.
    "scripts/lint/tools-check.py",
)


def find_tool(name: str, which: Callable[[str], str | None] = shutil.which) -> str | None:
    """The repo's .tools/bin first, as lint prefers it, then PATH."""
    local = ROOT / ".tools" / "bin" / name
    if local.is_file() and os.access(local, os.X_OK):
        return str(local)
    return which(name)


def split_gates(
    gates: list[tuple[str, list[str]]], which: Callable[[str], str | None] = shutil.which
) -> tuple[list[tuple[str, list[str]]], list[str], list[str]]:
    """Gates to run (required tools resolved), skipped names, and gates missing a required tool."""
    keep: list[tuple[str, list[str]]] = []
    skipped: list[str] = []
    missing: list[str] = []
    for g in gates:
        n, cmd = g
        if n in REQUIRED:
            path = find_tool(REQUIRED[n], which)
            if path is None:
                missing.append(n)
            else:
                keep.append((n, [path, *cmd[1:]]))
        elif which(TOOLS.get(n, cmd[0])):
            keep.append(g)
        else:
            skipped.append(n)
    return keep, skipped, missing


def run(cmd: list[str]) -> tuple[int, str]:
    # A diff or a gate may print bytes that are not UTF-8: they are shown replaced, never raised.
    p = subprocess.run(
        cmd, cwd=ROOT, capture_output=True, encoding="utf-8", errors="replace", check=False
    )
    return p.returncode, (p.stdout + p.stderr).strip()


def show(spec: str) -> tuple[int, str | None]:
    """`git show <rev>:<path>`: the exit code, and the text or None when it is not UTF-8."""
    p = subprocess.run(["git", "show", spec], cwd=ROOT, capture_output=True, check=False)
    try:
        return p.returncode, p.stdout.decode("utf-8")
    except UnicodeDecodeError:
        return p.returncode, None


def binary_paths(sha: str) -> set[str]:
    """The paths git itself calls binary in a commit: `-` for both counts in --numstat."""
    _, out = run(["git", "diff", "--numstat", "--no-renames", f"{sha}~", sha])
    rows = (line.split("\t", 2) for line in out.splitlines())
    return {r[2] for r in rows if len(r) == 3 and r[0] == r[1] == "-"}


def changed(rng: str | None) -> list[str]:
    _, out = run(["git", "diff", "--name-only", rng or "HEAD"])
    return [f for f in out.splitlines() if f]


def selected(files: list[str]) -> list[tuple[str, list[str]]]:
    def hits(keys: tuple[str, ...]) -> bool:
        return not keys or any(f.endswith(k) or f.startswith(k) for f in files for k in keys)

    return [(name, cmd) for name, cmd, keys in GATES if hits(keys)]


def makefile_lint_scripts(makefile: str) -> set[str]:
    """Every scripts/lint script any Makefile recipe runs."""
    return set(re.findall(r"scripts/lint/[\w-]+\.(?:py|sh)", makefile))


def ungated(makefile: str, gates: list[Gate] | None = None) -> list[str]:
    """Makefile lint scripts that are in neither GATES nor CARGO_ONLY_LINTS."""
    cmds = {a for _, cmd, _ in (gates or GATES) for a in cmd}
    return sorted(makefile_lint_scripts(makefile) - cmds - set(CARGO_ONLY_LINTS))


def is_test_path(path: str) -> bool:
    name = PurePosixPath(path).name
    return (
        "/tests/" in f"/{path}"
        or name.endswith(("tests.rs", "_tests.rs"))
        or path.startswith("crates/gitterrace-testkit/")
    )


def prod_removals(path: str, removed: list[int], old: str) -> list[int]:
    """Non-blank old-side lines a test commit removed from product code in `path`."""
    if is_test_path(path) or not path.startswith("crates/"):
        return []
    lines = old.splitlines()
    removed = [n for n in removed if 0 < n <= len(lines) and lines[n - 1].strip()]
    if not path.endswith(".rs"):
        return removed
    cut = next((i + 1 for i, s in enumerate(lines) if s.strip() == "#[cfg(test)]"), None)
    return removed if cut is None else [n for n in removed if n < cut]


def removed_lines(diff: str) -> dict[str, list[int]]:
    """Old-side removed line numbers per file, from a `git show -U0` diff."""
    out: dict[str, list[int]] = {}
    path = None
    for line in diff.splitlines():
        if line.startswith("--- "):
            path = line[6:] if line.startswith("--- a/") else None
        elif line.startswith("@@ ") and path:
            start, _, count = line.split()[1].lstrip("-").partition(",")
            n = int(count) if count else 1
            out.setdefault(path, []).extend(range(int(start), int(start) + n))
    return out


def test_commits_removing_product(rng: str) -> list[str]:
    _, shas = run(["git", "rev-list", "--no-merges", rng])
    hits = []
    for sha in shas.split():
        _, subject = run(["git", "log", "-1", "--format=%s", sha])
        if not subject.startswith(("test(", "test:")):
            continue
        _, diff = run(["git", "show", "-U0", "--format=", sha])
        for path, removed in removed_lines(diff).items():
            code, old = run(["git", "show", f"{sha}~:{path}"])
            bad = prod_removals(path, removed, old) if code == 0 else []
            if bad:
                hits.append(f"{sha[:9]} {path}: {len(bad)} product line(s) from line {bad[0]}")
    return hits


GEN_BEGIN = re.compile(r"^<!-- BEGIN GENERATED: ([\w-]+) -->$")
GEN_NOTE = "make docs-gen"
TRAILER = "Changed-behavior:"
# A key's description is its doc comment in the registry, or a line of prose in the page.
KEY_DOC_FILES = ("crates/gitterrace-config/src/schema.rs", "docs/configuration.md")


def gen_blocks(text: str) -> dict[str, str]:
    """The body of every `<!-- BEGIN GENERATED: id -->` block, by id."""
    out: dict[str, str] = {}
    cur, body = None, []
    for line in text.splitlines():
        m = GEN_BEGIN.match(line)
        if m and cur is None:
            cur, body = m.group(1), []
        elif cur and line == f"<!-- END GENERATED: {cur} -->":
            out[cur] = "\n".join(body)
            cur = None
        elif cur:
            body.append(line)
    return out


def hand_edited(old: str, new: str) -> list[str]:
    """Ids of generated blocks present in both texts whose body differs."""
    a, b = gen_blocks(old), gen_blocks(new)
    return sorted(i for i in a.keys() & b.keys() if a[i] != b[i])


def commits_editing_generated(rng: str) -> tuple[list[str], list[str]]:
    """Commits that change a GENERATED block without `make docs-gen` in the message, and the
    files left unread as `sha path`.

    The blocks come from several generators, so a block is not mapped to one registry: the
    commit says it regenerated them, or it is a hand edit the docs-gen gate would undo. A file
    that is not text (an image, or bytes that are not UTF-8) holds no block to compare. It is
    skipped by name, so a text file wrongly taken for binary shows in the output.
    """
    _, shas = run(["git", "rev-list", "--no-merges", rng])
    hits, skipped = [], []
    for sha in shas.split():
        _, msg = run(["git", "log", "-1", "--format=%B", sha])
        if GEN_NOTE in msg:
            continue
        binary = binary_paths(sha)
        _, names = run(["git", "diff", "--name-only", f"{sha}~", sha])
        for path in names.splitlines():
            if path in binary:
                skipped.append(f"{sha[:9]} {path}")
                continue
            c1, old = show(f"{sha}~:{path}")
            c2, new = show(f"{sha}:{path}")
            if (c2 == 0 and new is None) or (c1 == 0 and old is None):
                skipped.append(f"{sha[:9]} {path}")
                continue
            if c1 or c2 or old is None or new is None or "BEGIN GENERATED" not in new:
                continue
            for i in hand_edited(old, new):
                hits.append(f"{sha[:9]} {path}: block '{i}' changed without '{GEN_NOTE}'")
    return hits, skipped


def doc_lines_changed(path: str, diff: str) -> bool:
    """Whether a diff of `path` adds or removes a key description line."""
    for ln in diff.splitlines():
        if ln[:1] not in "+-" or ln[:3] in ("+++", "---"):
            continue
        body = ln[1:].strip()
        if path.endswith(".rs"):
            if body.startswith("///"):
                return True
        elif body and not body.startswith(("<!--", "|")):
            return True
    return False


def commits_needing_trailer(rng: str) -> list[str]:
    """Commits that change a config key's description without a Changed-behavior trailer.

    A hint, not a failure: a typo fix also edits a description. The trailer is what puts a
    changed meaning into the changelog, which refuses hand edits.
    """
    _, shas = run(["git", "rev-list", "--no-merges", rng])
    hits = []
    for sha in shas.split():
        _, msg = run(["git", "log", "-1", "--format=%B", sha])
        if any(ln.startswith(TRAILER) for ln in msg.splitlines()):
            continue
        for path in KEY_DOC_FILES:
            _, diff = run(["git", "diff", "-U0", f"{sha}~", sha, "--", path])
            if doc_lines_changed(path, diff):
                hits.append(f"{sha[:9]} {path}: key description changed without '{TRAILER}'")
    return hits


PROOF_PATHS = ("crates/", "Cargo.toml", "Cargo.lock")


def lacks_compile_proof(files: list[str], tip: str, root: Path | None = None) -> bool:
    """A range that touches the Rust workspace needs a compile-proof record for its tip
    (scripts/dev/proof-run.py): the lane proved the delivery compiles and passes clippy
    before handing over. A record without the clippy line counts as missing."""
    if not any(f.startswith(PROOF_PATHS) for f in files):
        return False
    cwd = str(root or ROOT)
    return (
        subprocess.run(
            [PY, str(ROOT / "scripts/dev/proof-run.py"), "--has-clippy", tip],
            cwd=cwd,
            capture_output=True,
            check=False,
        ).returncode
        != 0
    )


def self_test() -> int:
    ok = run([PY, "-c", "raise SystemExit(3)"])[0] == 3
    rust = "fn a() {}\nfn b() {}\n\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n"
    ok = ok and prod_removals("crates/x/src/a.rs", [1, 2, 3, 6], rust) == [1, 2]
    ok = ok and not prod_removals("crates/x/src/tests.rs", [1], rust)
    ok = ok and not prod_removals("scripts/x.py", [1], "x\n")
    diff = "--- a/crates/x/src/a.rs\n+++ b/crates/x/src/a.rs\n@@ -2,2 +1,0 @@\n-x\n-y\n"
    ok = ok and removed_lines(diff) == {"crates/x/src/a.rs": [2, 3]}
    ok = ok and {"ruff-check", "ruff-format"} <= {n for n, _ in selected(["a.py"])}
    ok = ok and [n for n, _ in selected(["crates/a/src/x.css"])].count("css-button") == 1
    ok = ok and "css-button" not in [n for n, _ in selected(["crates/a/src/x.rs"])]
    blk = "x\n<!-- BEGIN GENERATED: k -->\n{}\n<!-- END GENERATED: k -->\ny\n"
    ok = ok and hand_edited(blk.format("a"), blk.format("b")) == ["k"]  # red: hand edit
    ok = ok and not hand_edited(blk.format("a"), blk.format("a").replace("x\n", "z\n"))
    ok = ok and not hand_edited("p\n", blk.format("b"))
    rs, md = KEY_DOC_FILES
    ok = ok and doc_lines_changed(rs, "-    /// Old.\n+    /// New.\n")  # red: doc edit
    ok = ok and not doc_lines_changed(rs, "+    pub x: u8,\n")
    ok = ok and doc_lines_changed(md, "+Folding moved.\n")
    ok = ok and not doc_lines_changed(md, "+<!-- END GENERATED: k -->\n+| a | b |\n")
    ok = ok and gen_blocks(blk.format("a\nb")) == {"k": "a\nb"}
    with tempfile.TemporaryDirectory() as d:
        g = ["git", "-C", d, "-c", "user.name=t", "-c", "user.email=t@t"]
        f = Path(d, "a.md")
        subprocess.run([*g, "init", "-q"], check=True)
        for body, msg in (
            ("a", "docs: add"),
            ("b", "docs: edit"),
            ("c", "docs: regen\n\nmake docs-gen"),
        ):
            f.write_text(blk.format(body), encoding="utf-8")
            subprocess.run([*g, "add", "a.md"], check=True)
            subprocess.run([*g, "commit", "-qm", msg], check=True)
        # A commit with files that are not UTF-8 text: one git calls binary, one it does not.
        Path(d, "b.bin").write_bytes(b"\x00\x84\x01")
        Path(d, "c.txt").write_bytes(b"x\xe9 <!-- BEGIN GENERATED: k -->\n")
        subprocess.run([*g, "add", "b.bin", "c.txt"], check=True)
        subprocess.run([*g, "commit", "-qm", "test: add fixtures"], check=True)
        _, shas = run(["git", "-C", d, "rev-list", "--reverse", "HEAD"])
        global ROOT
        keep, ROOT = ROOT, Path(d)
        try:
            rng = f"{shas.split()[0]}..HEAD"
            hits, skipped = commits_editing_generated(rng)
            removals = test_commits_removing_product(rng)
        finally:
            ROOT = keep
        ok = ok and len(hits) == 1 and "'k'" in hits[0]
        ok = ok and [s.split(" ", 1)[1] for s in skipped] == ["b.bin", "c.txt"]
        ok = ok and not removals
    ok = ok and not lacks_compile_proof(["scripts/x.py"], "HEAD")  # no Rust, no proof needed
    ok = ok and lacks_compile_proof(["crates/a/src/x.rs"], "no-such-rev")  # red: no record
    with tempfile.TemporaryDirectory() as d:
        g = ["git", "-C", d, "-c", "user.name=t", "-c", "user.email=t@t"]
        subprocess.run([*g, "init", "-q"], check=True)
        subprocess.run([*g, "commit", "-q", "--allow-empty", "-m", "x"], check=True)
        _, sha = run(["git", "-C", d, "rev-parse", "HEAD"])
        ok = ok and lacks_compile_proof(["crates/a/src/x.rs"], "HEAD", Path(d))
        Path(d, ".git/compile-proof").mkdir()
        Path(d, ".git/compile-proof", sha).write_text(f"{sha}\ncargo check\n", encoding="utf-8")
        ok = ok and lacks_compile_proof(["crates/a/src/x.rs"], "HEAD", Path(d))  # red: no clippy
        Path(d, ".git/compile-proof", sha).write_text(f"{sha}\nc\nclippy: c\n", encoding="utf-8")
        ok = ok and not lacks_compile_proof(["crates/a/src/x.rs"], "HEAD", Path(d))  # green
    mk = (ROOT / "Makefile").read_text(encoding="utf-8")
    ok = ok and not ungated(mk)
    ok = ok and ungated(mk, [g for g in GATES if g[0] != "docs-install"]) == [
        "scripts/lint/docs-install-check.py"
    ]
    names = {g[0] for g in GATES}
    ok = ok and {"pyright", "tsc", "browser-sleeps", "vale-rs", "vale-md"} <= names
    ok = ok and all("no lint.toml step" not in c[-1] for _, c, _ in GATES)
    ok = ok and "tsc" in [n for n, _ in selected(["scripts/verify/browser/x-lib.mjs"])]
    ok = ok and "pyright" in [n for n, _ in selected(["scripts/lint/x.py"])]
    ok = ok and "tsc" not in [n for n, _ in selected(["a.py"])]
    # red before: a script-only fix skipped the changelog its subject had moved
    ok = ok and "changelog" in [n for n, _ in selected(["scripts/bench/x.py"])]
    # red before: a Rust change reached the landing gate without the conventions test
    ok = ok and "conventions" in [n for n, _ in selected(["crates/a/src/x.rs"])]
    ok = ok and "conventions" not in [n for n, _ in selected(["a.py"])]
    # red before: a checkout without ruff skipped the ruff gates and a format error landed
    keep, _, miss = split_gates(selected(["a.py"]), which=lambda _n: None)
    ok = ok and miss == ["ruff-check", "ruff-format"] and "ruff-format" not in [g[0] for g in keep]
    _, _, miss = split_gates(selected(["a.py"]), which=lambda n: "/x/" + n)
    ok = ok and not miss
    _, _, miss = split_gates(selected(["a.md"]), which=lambda _n: None)
    ok = ok and not miss
    print("commits-check self-test", "ok" if ok else "FAILED")
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    ap.add_argument("--range", help="A..B, the commits to accept; default: the working tree")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    files = changed(a.range)
    if not files:
        print("commits-check: nothing changed")
        return 0
    print("files:\n  " + "\n  ".join(files))
    print("diffstat:\n" + run(["git", "diff", "--stat", a.range or "HEAD"])[1])
    gates = selected(files)
    gates, skipped, missing = split_gates(gates)
    for n in skipped:
        print(f"SKIP {n}: {TOOLS.get(n, dict((g[0], g[1][0]) for g in GATES)[n])} is not on PATH")
    for n in missing:
        print(f"FAIL {n}: ruff not found. {RUFF_HINT}")
    print("gates: " + ", ".join(n for n, _ in gates))
    with ThreadPoolExecutor() as pool:
        results = list(pool.map(lambda g: (g[0], *run(g[1])), gates))
    fails = len(missing)
    for name, code, out in results:
        if code:
            fails += 1
            print(out)
        print(f"{'FAIL' if code else 'PASS'} {name}")
    if a.range:
        hits = test_commits_removing_product(a.range)
        for h in hits:
            print(h)
        print(f"{'FAIL' if hits else 'PASS'} test-commits-keep-product")
        fails += bool(hits)
        hits, skipped = commits_editing_generated(a.range)
        for s in skipped:
            print(f"SKIP generated-blocks-regenerated {s}: not UTF-8 text")
        for h in hits:
            print(h)
        print(f"{'FAIL' if hits else 'PASS'} generated-blocks-regenerated")
        fails += bool(hits)
        for h in commits_needing_trailer(a.range):
            print(f"HINT {h}")
        base, _, tip = a.range.partition("..")
        # CI's commit-dates lint, here so an amend or rebase that split the dates fails before
        # a push and not after a 40 minute run.
        code, out = run([PY, "vendor/schwarzwald/kit/lint/commit-dates.py", "--base", base])
        if code:
            print(out)
        print(f"{'FAIL' if code else 'PASS'} commit-dates")
        fails += bool(code)
        # land-check reads messages over BASE..HEAD, so it speaks for the range only at HEAD.
        if run(["git", "rev-parse", tip or "HEAD"])[1] == run(["git", "rev-parse", "HEAD"])[1]:
            code, out = run(["bash", "scripts/land-check.sh", "--messages", base])
            if code:
                print(out)
            print(f"{'FAIL' if code else 'PASS'} messages")
            fails += bool(code)
        else:
            print(f"SKIP messages: check out {tip} to run them")
    if a.range:
        _, tip = a.range.partition("..")[::2]
        miss = lacks_compile_proof(files, tip or "HEAD")
        if miss:
            print(
                "no compile-proof record with clippy for the tip:"
                " run scripts/dev/proof-run.py in the clone"
            )
        print(f"{'FAIL' if miss else 'PASS'} compile-proof")
        fails += miss
    if any(f.endswith(".rs") for f in files):
        print("still needs a build: " + ", ".join(CARGO_ONLY) + " (scripts/land-check.sh)")
    print("Judgement is not checked here: read the diff for comments that earn their place.")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
