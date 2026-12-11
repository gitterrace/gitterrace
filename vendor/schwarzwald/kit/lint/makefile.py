#!/usr/bin/env python3
"""CONV-MAKEFILE: a product's Makefile is a thin index, its fragments are small and its logic is in scripts.

contract/makefile.md is the convention. The files read are the Makefiles of lint.toml `[scope] make`
(the roots) and every tracked `mk/*.mk` (the fragments).

1. Size: a root has at most `root_max` lines (150), a fragment `fragment_max` (300) and
   `targets_max` public targets (40), a recipe `recipe_max` physical lines (5).
2. Recipes are glue: no shell control flow (if, for, while, case), no `;` chain of more than two
   commands, no `rc=0; ... exit $$rc` collector, no inline interpreter (python -c, perl -e, awk over
   three lines). Logic goes to scripts/<area>/.
3. Names: every public target has a `## name: text` line (at most `help_max` characters, no final
   stop), an internal target starts with `_` and has none, and a target of mk/<area>.mk is a verb or
   starts with `<area>-`.
4. The root includes the kit's mk/kit.mk first, then its areas, mk/verbs.mk, and the kit's help.mk
   last. No wildcard include, no orphan fragment in mk/.
5. Hooks and CI never call an internal `_` target: `.githooks/`, `scripts/hooks/`, `hooks/` and
   `.github/workflows/` are read for `make _name`.
6. Ratchet: with `[make] baseline` the findings a product has today are accepted per file and
   may only fall (a rise, a new file, or a count left above today's fails).
7. No kit job redone: the aggregate verbs check, gate, lint and test come from mk/verbs.mk, and a
   Makefile does not set its own LOCK, SHARED_PY or require helper, probe the load average or read
   a release date from git.

`[make]` keys: the budgets (lowered, never raised past the defaults) and `known`, the Makefiles a
product has not migrated yet. A file in `known` is skipped and the list may only shrink.

  makefile.py [--repo DIR]
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

sys.dont_write_bytecode = True  # the copy in a product stays equal to its manifest
sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))
import config  # noqa: E402

RULE = "CONV-MAKEFILE"
LIMITS = {
    "root_max": 150,
    "fragment_max": 300,
    "recipe_max": 5,
    "targets_max": 40,
    "help_max": 120,
}
AGGREGATES = {"check", "gate", "lint", "test", "release"}
# Verbs that belong to no area (contract/makefile.md) and may sit in any fragment or the root.
VERBS = AGGREGATES | {
    "deps",
    "setup",
    "build",
    "run",
    "fmt",
    "generate",
    "check-generated",
    "release",
    "deploy",
    "doc",
    "gc",
    "clean",
    "install",
    "help",
}
TARGET = re.compile(r"^([A-Za-z0-9_.%-]+(?: [A-Za-z0-9_.%-]+)*)\s*:(?![=:])")
DOC = re.compile(r"^## ([A-Za-z0-9_.-]+): (\S.*)$")
INCLUDE = re.compile(r"^-?include\s+(\S+)\s*$")
CONTROL = re.compile(
    r"(?:^|;|&&|\|\||\bthen\b|\bdo\b|\belse\b|\{)\s*(if|for|while|case)\s"
)
COLLECTOR = re.compile(r"\brc=0\s*;")
INLINE = re.compile(r"\b(?:python3?|perl|ruby|node)\s+-[ce]\b")
# Kit jobs a product must not redo, on non-comment lines.
REDONE = [
    (
        re.compile(r"^(?:LOCK|SHARED_PY|QUIET)\s*[:?]?="),
        "sets its own {0}, the kit's mk/kit.mk provides it",
    ),
    (
        re.compile(r"^require(?:_tool)?\s*="),
        "defines its own require helper, the kit's mk/kit.mk provides it",
    ),
    (
        re.compile(r"uptime|vm\.loadavg|/proc/loadavg"),
        "probes the load average, tools/quiet.sh does",
    ),
    (
        re.compile(r"git log\b.*--(?:format|pretty)=[^ ]*%[ac][dist]"),
        "reads a date from git log, tools/release-date.sh does",
    ),
]


def recipes(lines: list[str]) -> list[tuple[str, int, list[str]]]:
    """(target, line number, recipe lines) for each rule. A recipe is the tab lines under a target."""
    out: list[tuple[str, int, list[str]]] = []
    cur: tuple[str, int, list[str]] | None = None
    for n, line in enumerate(lines, 1):
        m = TARGET.match(line)
        if m and not line.startswith("\t") and not line.startswith("#"):
            cur = (m.group(1), n, [])
            out.append(cur)
        elif line.startswith("\t") and cur is not None:
            cur[2].append(line)
        elif line.strip() and not line.startswith("#"):
            cur = None
    return out


def shell_text(body: list[str]) -> str:
    """The recipe as one shell string: continuation lines joined, `@` and `-` prefixes dropped."""
    text = " ".join(x.strip().removesuffix("\\").strip() for x in body)
    return re.sub(r"(?:^|(?<=; ))[@+-]+", "", text)


def too_chained(text: str) -> bool:
    flat = re.sub(r"\$\([^()]*\)|'[^']*'|\"[^\"]*\"|\\;|;;", "", text)
    return flat.count(";") > 2


def problems(
    rel: str,
    text: str,
    is_root: bool,
    area: str,
    limits: dict[str, int],
    siblings: list[str],
) -> list[str]:
    lines = text.splitlines()
    out = []
    cap = limits["root_max"] if is_root else limits["fragment_max"]
    if len(lines) > cap:
        out.append(
            f"{rel}: {len(lines)} lines, the {'root Makefile' if is_root else 'fragment'} budget is {cap}"
        )
    docs = {}
    for n, line in enumerate(lines, 1):
        m = DOC.match(line)
        if m:
            docs[m.group(1)] = n
            if len(line) - 3 > limits["help_max"] or m.group(2).endswith("."):
                out.append(
                    f"{rel}:{n}: ## {m.group(1)}: at most {limits['help_max']} characters, no final stop"
                )
    public = []
    for target, n, body in recipes(lines):
        for t in target.split():
            if t.startswith(".") or "%" in t:
                continue
            if t.startswith("_"):
                if t in docs:
                    out.append(
                        f"{rel}:{docs[t]}: ## {t} documents an internal target, drop the line or the underscore"
                    )
                continue
            if not body and t not in docs and target.count(" ") == 0 and not is_root:
                pass  # a dependency-only target still needs its line, checked below
            public.append((t, n))
            if t not in docs and t != "help":
                out.append(
                    f"{rel}:{n}: {t} has no ## line: document it or name it _{t}"
                )
            if t in AGGREGATES:
                out.append(
                    f"{rel}:{n}: {t} is defined by the kit's mk/verbs.mk, add to {t.upper()}_STEPS instead"
                )
            if (
                not is_root
                and area
                and t not in VERBS
                and t != area
                and not t.startswith(area + "-")
            ):
                out.append(
                    f"{rel}:{n}: {t} is not a verb and does not start with {area}-"
                )
        if len(body) > limits["recipe_max"]:
            out.append(
                f"{rel}:{n}: the recipe of {target} is {len(body)} lines, the budget is "
                f"{limits['recipe_max']}: move it to a script"
            )
        sh = shell_text(body)
        if COLLECTOR.search(sh):
            out.append(
                f"{rel}:{n}: {target} collects exit codes by hand, use a *_STEPS list (tools/make-steps.sh)"
            )
        elif CONTROL.search(sh):
            out.append(
                f"{rel}:{n}: {target} has shell control flow in its recipe: move it to a script"
            )
        elif too_chained(sh):
            out.append(
                f"{rel}:{n}: {target} chains more than two commands with `;`: move it to a script"
            )
        if INLINE.search(sh) or (len(body) > 3 and re.search(r"\bawk\b", sh)):
            out.append(
                f"{rel}:{n}: {target} runs an inline interpreter: move it to a script"
            )
    if len(public) > limits["targets_max"]:
        out.append(
            f"{rel}: {len(public)} public targets, the budget is {limits['targets_max']}: two areas"
        )
    for n, line in enumerate(lines, 1):
        if line.startswith(("#", "\t")):
            continue
        for pat, why in REDONE:
            m = pat.search(line)
            if m:
                out.append(
                    f"{rel}:{n}: {why.format(m.group(0).split()[0].rstrip(':?='))}"
                )
    if is_root:
        out += include_problems(rel, lines, siblings)
    return out


def include_problems(rel: str, lines: list[str], fragments: list[str]) -> list[str]:
    inc = [(n, m.group(1)) for n, l in enumerate(lines, 1) if (m := INCLUDE.match(l))]
    out = []
    for n, l in enumerate(lines, 1):
        if re.match(r"^-?include\b", l) and ("*" in l or "$(wildcard" in l):
            out.append(
                f"{rel}:{n}: a wildcard include hides what runs and in what order, name each fragment"
            )
    paths = [p for _, p in inc]
    ends = lambda s: next((i for i, p in enumerate(paths) if p.endswith(s)), None)  # noqa: E731
    kit, verbs, help_ = ends("mk/kit.mk"), ends("mk/verbs.mk"), ends("help.mk")
    if kit is None:
        out.append(f"{rel}: does not include the kit's mk/kit.mk")
    if kit not in (None, 0):
        out.append(f"{rel}: mk/kit.mk must be the first include")
    if verbs is None:
        out.append(f"{rel}: does not include the kit's mk/verbs.mk")
    if help_ is None:
        out.append(f"{rel}: does not include the kit's help.mk")
    elif help_ != len(paths) - 1:
        out.append(f"{rel}: help.mk must be the last include")
    if None not in (verbs, help_) and verbs > help_:
        out.append(f"{rel}: mk/verbs.mk must come before help.mk")
    if None not in (kit, verbs):
        for i, p in enumerate(paths):
            if p.startswith("mk/") and not (kit < i < verbs):
                out.append(f"{rel}: {p} must sit between mk/kit.mk and mk/verbs.mk")
    for frag in fragments:
        if frag not in paths:
            out.append(f"{rel}: {frag} is never included")
    return out


def limits_of(cfg: dict) -> dict[str, int]:
    """The configured budgets, never above the defaults: a product may only be stricter."""
    got = cfg["make"]
    return {k: min(v, int(got.get(k, v))) for k, v in LIMITS.items()}


def check(
    root_files: dict[str, str], frag_files: dict[str, str], limits: dict[str, int]
) -> list[str]:
    out = []
    for rel, text in root_files.items():
        out += problems(rel, text, True, "", limits, sorted(frag_files))
    for rel, text in frag_files.items():
        out += problems(rel, text, False, Path(rel).stem.split("-")[0], limits, [])
    return out


HOOK_FILES = re.compile(r"(?:\.githooks|scripts/hooks|hooks|\.github/workflows)/[^/]+")
INTERNAL_CALL = re.compile(r"\bmake\b[^\n#|;&]*?\s(_[A-Za-z0-9._-]+)")


def hook_problems(files: dict[str, str]) -> list[str]:
    """A hook or workflow that runs `make _x` reaches past the menu into a step."""
    out = []
    for rel, text in files.items():
        for n, line in enumerate(text.splitlines(), 1):
            m = INTERNAL_CALL.search(line)
            if m:
                out.append(
                    f"{rel}:{n}: calls the internal target {m.group(1)}, call a public one"
                )
    return out


def ratchet(found: list[str], baseline: str) -> list[str]:
    """Compare the findings per file with the baseline text (`path: count` lines)."""
    counts: dict[str, int] = {}
    for f in found:
        counts[f.split(":", 1)[0]] = counts.get(f.split(":", 1)[0], 0) + 1
    base: dict[str, int] = {}
    for line in baseline.splitlines():
        m = re.fullmatch(r"(\S+): (\d+)", line.strip())
        if m:
            base[m.group(1)] = int(m.group(2))
    out = []
    for path, n in sorted(counts.items()):
        allowed = base.get(path, 0)
        if n > allowed:
            out += [f for f in found if f.split(":", 1)[0] == path][:5]
            out.append(f"{path}: {n} findings, the baseline allows {allowed}")
    for path, allowed in sorted(base.items()):
        if counts.get(path, 0) < allowed:
            out.append(
                f"{path}: {counts.get(path, 0)} findings, the baseline still says {allowed}: lower it"
            )
    return out


GOOD = "include vendor/k/mk/kit.mk\ninclude mk/rust.mk\ninclude vendor/k/mk/verbs.mk\ninclude vendor/k/configs/help.mk\n"
FRAG = ".PHONY: rust-fmt\n## rust-fmt: Format check\nrust-fmt:\n\tcargo fmt\n"


def self_test() -> bool:
    def bad(root: str = GOOD, frag: str = FRAG) -> int:
        return len(check({"Makefile": root}, {"mk/rust.mk": frag}, LIMITS))

    cases = [
        bad() == 0,
        bad(frag=FRAG + "x:\n\ta\n\tb\n\tc\n\td\n\te\n\tf\n") > 0,
        bad(frag=FRAG.replace("\tcargo fmt", "\t@rc=0; cargo fmt || rc=$$?; exit $$rc"))
        > 0,
        bad(frag=FRAG.replace("\tcargo fmt", "\t@for d in a b; do cargo fmt; done"))
        > 0,
        bad(
            frag=FRAG.replace(
                "\tcargo fmt", "\t@$(if $(FIX),cargo fmt,cargo fmt --check)"
            )
        )
        == 0,
        bad(frag=FRAG.replace("\tcargo fmt", "\tpython3 -c 'print(1)'")) > 0,
        bad(frag=FRAG.replace("## rust-fmt: Format check\n", "")) > 0,
        bad(frag=FRAG + "_h:\n\ttrue\n## _h: Hidden\n") > 0,
        bad(
            frag=FRAG.replace("rust-fmt:\n", "apple-x:\n").replace(
                "## rust-fmt", "## apple-x"
            )
        )
        > 0,
        bad(frag=FRAG + "check:\n\ttrue\n") > 0,
        bad(root=GOOD.replace("include vendor/k/mk/kit.mk\n", "")) > 0,
        bad(root=GOOD + "include mk/*.mk\n") > 0,
        bad(root=GOOD.replace("include mk/rust.mk\n", "")) > 0,
        bad(root="LOCK := x\n" + GOOD) > 0,
        bad(root=GOOD + "\n" * 150) > 0,
        not hook_problems({".githooks/pre-commit": "make check\n"}),
        len(hook_problems({".githooks/pre-commit": "make -s _fmt-step\n"})) == 1,
        len(hook_problems({".github/workflows/ci.yml": "  run: make _x\n"})) == 1,
        not ratchet(["a:1: x"], "a: 1\n"),
        len(ratchet(["a:1: x", "a:2: y"], "a: 1\n")) > 0,
        len(ratchet(["b:1: x"], "a: 1\n")) > 1,
        len(ratchet([], "a: 1\n")) == 1,
    ]
    return config.self_check(
        RULE, all(cases), f"a planted defect must fail and a clean case pass: {cases}"
    )


def main(argv: list[str]) -> int:
    root, _ = config.take_repo(argv)
    cfg = config.load(root)
    if not self_test():
        return 2
    names = config.tracked(root, cfg["scope"]["exclude"])
    known = set(cfg["make"]["known"])
    roots = [
        n for n in names if config.matches(n, cfg["scope"]["make"]) and n not in known
    ]
    frags = [
        n
        for n in names
        if re.fullmatch(r"(?:.*/)?mk/[a-z0-9-]+\.mk", n)
        and n not in known
        and not n.startswith(("vendor/", "schwarzwald/kit/"))
    ]
    if not roots and not frags and not cfg["make"]["baseline"]:
        print(f"PASS [{RULE}] no Makefile outside `known`, nothing to check")
        return 0

    def read(n: str) -> str:
        return (root / n).read_text(encoding="utf-8", errors="replace")

    bad = check(
        {n: read(n) for n in roots}, {n: read(n) for n in frags}, limits_of(cfg)
    )
    bad += hook_problems(
        {n: read(n) for n in names if HOOK_FILES.fullmatch(n) and (root / n).is_file()}
    )
    if cfg["make"]["baseline"]:
        path = root / cfg["make"]["baseline"]
        text = path.read_text(encoding="utf-8") if path.is_file() else ""
        bad = ratchet(bad, text)
    return config.report(
        RULE,
        bad,
        f"{len(bad)} problem(s) in the Makefiles",
        f"{len(roots)} root and {len(frags)} fragment Makefile(s) are thin indexes",
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
