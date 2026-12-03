#!/usr/bin/env python3
"""Fail when a CI script requires a runner variable that one of our runners does not set.

`${VAR:?}` aborts the step when VAR is unset. Hosted runners and act's runner image
(deploy/test/act.Dockerfile, on catthehacker/ubuntu:act-latest, which `make act-check` runs
ci.yml in) set different variables: ImageVersion exists only on hosted runners, so the apt
action's `${ImageVersion:?}` passed hosted CI and failed act, which main's pre-push needs. A
required variable must be one both set (BOTH); anything else takes a default, `${VAR:-x}`.

Covers every run script in .github/workflows/*.yml and .github/actions/*/action.yml.

  python3 scripts/lint/runner-env-check.py              check the tree
  python3 scripts/lint/runner-env-check.py --self-test  prove each case goes red
"""

from __future__ import annotations

import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# Set on hosted Ubuntu runners and in act's runner image alike.
BOTH = {
    "ImageOS",
    "RUNNER_TEMP",
    "RUNNER_OS",
    "GITHUB_OUTPUT",
    "GITHUB_ENV",
    "GITHUB_PATH",
    "GITHUB_STEP_SUMMARY",
    "GITHUB_WORKSPACE",
    "GITHUB_ACTION_PATH",
    "HOME",
}
REQUIRED = re.compile(r"\$\{([A-Za-z_][A-Za-z0-9_]*):\?")


def files(root: Path) -> list[Path]:
    return sorted((root / ".github/workflows").glob("*.y*ml")) + sorted(
        (root / ".github/actions").glob("*/action.y*ml")
    )


def problems(root: Path) -> list[str]:
    bad = []
    for f in files(root):
        for n, line in enumerate(f.read_text().splitlines(), 1):
            if line.lstrip().startswith("#"):
                continue
            for var in REQUIRED.findall(line):
                if var not in BOTH:
                    bad.append(
                        f"{f.relative_to(root)}:{n}: ${{{var}:?}} aborts where {var} is unset; "
                        f"act's runner image may not set it, so give it a default"
                    )
    return bad


def self_test() -> int:
    ok = True
    cases = [
        ('echo "v=${ImageVersion:?}"', 1),
        ('echo "${SOME_HOSTED_ONLY:?}" "${ImageOS:?}"', 1),
        ('echo "os=${ImageOS:?}" "t=${RUNNER_TEMP:?}"', 0),
        ('echo "v=${ImageVersion:-none}"', 0),
        ("# a comment naming ${ImageVersion:?} passes", 0),
    ]
    for line, want in cases:
        d = Path(tempfile.mkdtemp(prefix="runner-env-"))
        (d / ".github/actions/x").mkdir(parents=True)
        (d / ".github/workflows").mkdir(parents=True)
        (d / ".github/actions/x/action.yml").write_text(
            "runs:\n  using: composite\n  steps:\n    - shell: bash\n"
            f"      run: |\n        {line}\n"
        )
        got = len(problems(d))
        if got != want:
            print(f"self-test FAIL: {line!r}: {got} finding(s), wanted {want}")
            ok = False
    print("runner-env-check self-test:", "ok" if ok else "FAILED")
    return 0 if ok else 1


def main(argv: list[str]) -> int:
    if argv == ["--self-test"]:
        return self_test()
    bad = problems(ROOT)
    for b in bad:
        print(f"FAIL {b}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
