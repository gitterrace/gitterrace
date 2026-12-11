#!/usr/bin/env python3
"""The self-test cases of scripts/release/push-check.py for the hosted-CI rule and the corrected
release date. Imported with importlib (the file name has a dash) by push-check.py, never run."""

from __future__ import annotations

import importlib
import os
import shutil
import sys
import tempfile
from collections.abc import Callable
from pathlib import Path

sys.dont_write_bytecode = True
lib = importlib.import_module("push-lib")

MAIN = "refs/heads/main"


def hosted_self_test(hosted_ci: Callable[..., tuple[list[str], list[str]]]) -> list[str]:
    fails = []
    with tempfile.TemporaryDirectory() as tmp:
        repo, bin_dir = Path(tmp, "repo"), Path(tmp, "bin")
        bin_dir.mkdir()
        lib.git(Path(tmp), "init", "-q", "-b", "main", str(repo))
        lib.git(repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty",
            "-m", "c")  # fmt: skip
        lib.git(repo, "update-ref", "refs/remotes/origin/main", "HEAD")
        stub = bin_dir / "gh"
        old = {k: os.environ.get(k) for k in ("PATH", "TEST_ALLOW_PENDING_CI", "TEST_ALLOW_RED_CI")}
        os.environ.pop("TEST_ALLOW_PENDING_CI", None)
        os.environ.pop("TEST_ALLOW_RED_CI", None)
        # Only the stub dir and links to what the cases run (git, and cat for the stub): a runner
        # image ships gh in /usr/bin, so any system dir on PATH would let the real gh answer.
        for tool in ("git", "cat"):
            real = shutil.which(tool)
            if real is None:
                sys.exit(f"push-check self-test: {tool} not found")
            (bin_dir / tool).symlink_to(real)
        os.environ["PATH"] = str(bin_dir)
        if shutil.which("gh"):
            fails.append("gh leaked into the stub PATH")

        def case(
            name: str,
            out: str | None,
            want_bad: str,
            want_warn: str,
            pending_ok: bool = False,
            red_id: str = "",
            jobs: str = "not json",
            proof: set[str] | None = None,
        ):
            if out is None:
                stub.unlink(missing_ok=True)
            else:
                # `gh run view` answers the job list, every other call the run list.
                stub.write_text(
                    f"#!/bin/sh\nif [ \"$2\" = view ]; then cat <<'J'\n{jobs}\nJ\n"
                    f"else cat <<'J'\n{out}\nJ\nfi\n"
                )
                stub.chmod(0o755)
            if pending_ok:
                os.environ["TEST_ALLOW_PENDING_CI"] = "1"
            if red_id:
                os.environ["TEST_ALLOW_RED_CI"] = red_id
            bad, warn = hosted_ci(repo, "origin", proof)
            os.environ.pop("TEST_ALLOW_PENDING_CI", None)
            os.environ.pop("TEST_ALLOW_RED_CI", None)
            if want_bad not in " ".join(bad) or (not want_bad and bad):
                fails.append(f"hosted {name}: refusals {bad}")
            if want_warn not in " ".join(warn) or (not want_warn and warn):
                fails.append(f"hosted {name}: warnings {warn}")

        ok = '{"name":"ci","conclusion":"success","status":"completed"}'
        red = (
            '{"name":"reproducible-build","conclusion":"failure",'
            '"status":"completed","databaseId":77}'
        )
        run = '{"name":"ci","conclusion":"","status":"in_progress"}'
        case("red run names the job", f"[{ok},{red}]", "reproducible-build", "")
        case("green run passes", f"[{ok}]", "", "")
        case("pending run refuses", f"[{run}]", "still running", "")
        for state in ("queued", "waiting", "requested", "pending", "in_progress", "brand_new", ""):
            st = f'{{"name":"ci","conclusion":null,"status":"{state}"}}'
            case(f"non-terminal state {state!r} reads pending", f"[{ok},{st}]", "still running", "")
        nocon = '{"name":"ci","conclusion":"","status":"completed"}'
        case("completed with no conclusion reads pending", f"[{nocon}]", "still running", "")
        case(
            "no-runner job passes with the harness override", f"[{nocon}]", "", "", pending_ok=True
        )
        case("pending run with the harness override", f"[{run}]", "", "", pending_ok=True)

        def job(name: str, conclusion: str, steps: str | None = "[]") -> str:
            listed = "" if steps is None else f',"steps":{steps}'
            return f'{{"name":"{name}","status":"completed","conclusion":"{conclusion}"{listed}}}'

        def jobs_of(*js: str) -> str:
            return f'{{"jobs":[{",".join(js)}]}}'

        step = '[{"name":"Set up job","status":"completed","conclusion":"success"}]'
        green = job("lint", "success", step)
        lost = jobs_of(green, job("mac", "cancelled"), job("after", "skipped"))
        case("a job cancelled before a step reads pending", f"[{red}]", "no verdict", "", jobs=lost)
        case("a no-runner run is never a pass", f"[{ok},{red}]", "re-run it", "", jobs=lost)
        case("a no-runner run with the harness override", f"[{red}]", "", "", True, jobs=lost)
        case("a named no-runner run stays overridable", f"[{red}]", "", "", red_id="77", jobs=lost)
        for name, js in (
            ("a cancel after steps ran", jobs_of(green, job("mac", "cancelled", step))),
            (
                "a failed job beside a no-runner one",
                jobs_of(job("mac", "cancelled"), job("t", "failure", step)),
            ),
            ("a failed job with no steps", jobs_of(job("t", "failure"))),
            ("a cancelled job without a step list", jobs_of(job("mac", "cancelled", None))),
            ("a run with only green jobs listed", jobs_of(green)),
            ("an empty job list", jobs_of()),
            ("a job list that is no list", '{"jobs":{}}'),
        ):
            case(f"{name} stays red", f"[{red}]", "reproducible-build failure", "", jobs=js)
            if "no verdict" in " ".join(hosted_ci(repo, "origin")[0]):
                fails.append(f"hosted {name}: read as pending")
        case("red run with the matching id passes", f"[{ok},{red}]", "", "", red_id="77")
        case(
            "red run with a wrong id is refused", f"[{ok},{red}]", "does not match", "", red_id="78"
        )
        case("red run with the id unset is refused", f"[{ok},{red}]", "reproducible-build", "")
        red2 = red.replace("77", "79").replace("reproducible-build", "check-linux")
        two = f"[{ok},{red},{red2}]"
        case("two red runs pass when both are named", two, "", "", red_id="77,79")
        case("two red runs refuse when one is named", two, "does not match", "", red_id="77")
        case(
            "a named id with no red run refuses",
            f"[{ok},{red}]",
            "does not match",
            "",
            red_id="77,78",
        )
        case(
            "red override does not pass a pending run", f"[{run}]", "still running", "", red_id="77"
        )
        case(
            "pending override does not pass a red run",
            f"[{red}]",
            "reproducible-build",
            "",
            pending_ok=True,
        )
        # The Tests: exception: the failed test must be proven fixed by the pushed range.
        log = "test web::cache::running_cache_rewritten ... FAILED\ntest other ... ok"
        fix = {"running_cache_rewritten"}
        case("a red test the range fixes passes", f"[{red}]", "", "", jobs=log, proof=fix)
        case(
            "a red test the range does not name",
            f"[{red}]",
            "reproducible",
            "",
            jobs=log,
            proof={"x"},
        )
        case("a red run with no proof", f"[{red}]", "reproducible", "", jobs=log, proof=set())
        case("a red run with no readable test", f"[{red}]", "reproducible", "", proof=fix)
        two_f = log + "\ntest second ... FAILED"
        case(
            "one of two failed tests proven", f"[{red}]", "reproducible", "", jobs=two_f, proof=fix
        )
        case("both failed tests proven", f"[{red}]", "", "", jobs=two_f, proof=fix | {"second"})
        case(
            "a wrong named id beats the proof",
            f"[{red}]",
            "does not match",
            "",
            red_id="78",
            jobs=log,
            proof=fix,
        )
        case("no gh only warns", None, "", "gh is not installed")
        case("gh failing only warns", "not json", "", "could not reach")
        for k, v in old.items():
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v
    return fails


def date_self_test(
    repo: Path, problems: Callable[..., list[str]], record_dir: Callable[..., Path]
) -> list[str]:
    """A released heading date corrected through release-dates passes, nothing else does."""
    fails = []
    base = "# Changelog\n\n## [2.0.0] - 2026-01-01\n\n- a\n"

    def land(log: str, dates: str | None = "") -> str:
        (repo / "CHANGELOG.md").write_text(log)
        d = repo / "schwarzwald/config"
        d.mkdir(parents=True, exist_ok=True)
        if dates is None:
            (d / "release-dates").unlink(missing_ok=True)
        else:
            (d / "release-dates").write_text(dates)
        lib.git(repo, "add", "-A")
        lib.git(repo, "commit", "-qm", "c")
        sha = lib.git(repo, "rev-parse", "HEAD")[1]
        for name in ("act-pass", "browser-pass"):
            record_dir(repo, name).mkdir(exist_ok=True)
            (record_dir(repo, name) / sha).write_text("t\n")
        return sha

    land(base)
    lib.git(repo, "tag", "v2.0.0")
    lib.git(repo, "push", "-q", "origin", "v2.0.0")
    fixed = base.replace("2026-01-01", "2026-01-02")
    day = "2.0.0 2026-01-02 published a day later\n"
    sha = land(fixed, day)
    got = problems(repo, "origin", [f"x {sha} {MAIN} {'0' * 40}"])
    if got:
        fails.append(f"date change backed by release-dates: want green, got {got}")
    sha = land(fixed, "")
    if not problems(repo, "origin", [f"x {sha} {MAIN} {'0' * 40}"]):
        fails.append("date change not backed by release-dates: want red")
    sha = land(fixed, "2.0.0 2026-01-03 other day\n")
    if not problems(repo, "origin", [f"x {sha} {MAIN} {'0' * 40}"]):
        fails.append("date change differing from release-dates: want red")
    sha = land(fixed, day + "2.0.0 2026-01-02 listed twice\n")
    if not problems(repo, "origin", [f"x {sha} {MAIN} {'0' * 40}"]):
        fails.append("two release-dates entries for one version: want red")
    sha = land(fixed, None)
    if not problems(repo, "origin", [f"x {sha} {MAIN} {'0' * 40}"]):
        fails.append("no release-dates file: want red")
    sha = land(fixed, "2.0.0 2026-1-2 malformed day\n")
    if not problems(repo, "origin", [f"x {sha} {MAIN} {'0' * 40}"]):
        fails.append("malformed release-dates day: want red")
    sha = land(fixed, "2.0.1 2026-01-02 another version\n")
    if not problems(repo, "origin", [f"x {sha} {MAIN} {'0' * 40}"]):
        fails.append("no release-dates entry for the version: want red")
    sha = land(fixed + "\n- body edit\n", day)
    if not problems(repo, "origin", [f"x {sha} {MAIN} {'0' * 40}"]):
        fails.append("body change beside a backed date: want red")
    sha = land(base + "\n- body edit\n", day)
    if not problems(repo, "origin", [f"x {sha} {MAIN} {'0' * 40}"]):
        fails.append("body change: want red")
    return fails


def changelog_self_test(drift: Callable[..., tuple[list[str], list[str]]]) -> list[str]:
    """Rule 7 on a fixture repo with the xtask run stubbed: stale is red, current is green, and
    a main that is not the checkout is red, since the check could not read it."""
    fails = []
    with tempfile.TemporaryDirectory() as tmp:
        repo = Path(tmp)
        for args in (["init", "-q", "-b", "main"], ["commit", "-q", "--allow-empty", "-m", "c"]):
            lib.git(repo, "-c", "user.name=t", "-c", "user.email=t@t", *args)
        head = lib.git(repo, "rev-parse", "HEAD")[1]
        if drift(repo, head, lambda _r: (1, "stale"))[0] == []:
            fails.append("a stale Unreleased block: want red")
        if drift(repo, head, lambda _r: (0, "ok")) != ([], []):
            fails.append("a current Unreleased block: want green")
        if not drift(repo, "1" * 40, lambda _r: (0, "ok"))[0]:
            fails.append("main that is not the checked-out commit: want red")
        if not drift(repo, head, lambda _r: (0, "ok"), have_cliff=False)[0]:
            fails.append("git-cliff missing: want red")
    return fails
