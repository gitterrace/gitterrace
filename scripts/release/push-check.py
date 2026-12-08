#!/usr/bin/env python3
"""The pre-push rules of a release, run by scripts/hooks/pre-push with git's stdin and args.

A push is refused when it would make CI read a changelog its tag does not match:
1. a `v*` tag whose commit has no `make release-gate` pass record (.git/release-gate/<sha>)
   naming that tag and the GitHub CI run that passed on the commit;
2. a `v*` tag pushed without main, or with a main at another commit: the tag travels only in
   the gate's one push of both (git hands a hook the refs, not --atomic itself, so the gate's
   push is the one place that pushes both);
3. main whose top CHANGELOG section is a released version (a v<x.y.z> tag, local or on the
   remote) whose text differs from that section at the tag, unless the same push moves the tag
   to the pushed main commit. That covers both an edit of a released section and main moving
   past its tag with section edits.
4. main at a commit with no pass record: `make act-check` (.git/act-pass/<sha>, ci.yml's push
   jobs through act) or `make release-gate` (hosted CI). Main stays green only if what lands
   on it ran CI first. An act-check pass also needs the Linux browser record
   (.git/browser-pass/<sha>, scripts/verify/browser-linux-run.sh); a release-gate pass has the
   hosted browser job instead.
5. main pushed while the hosted CI run of the remote's current main (`gh run list`) failed
   (the job is named) or has no verdict yet: it is still running, or every job of it that is
   not green was cancelled before a step started (GitHub gave it no runner), which a re-run
   settles. No gh or no network only warns, so offline work is never blocked.
   TEST_ALLOW_PENDING_CI=1 lets the harness pass a run without a verdict.
   TEST_ALLOW_RED_CI=<run id>[,<run id>...] lets the fix for a red main through: it passes only
   when the failed runs are exactly the ones named (a stale or partial list matches nothing),
   prints a loud line naming each run and its failed jobs, and leaves every other rule running
   (--no-verify skips them all).
6. any push (main or another branch) of a range that touches crates/ whose tip has no
   land-pass record (.git/land-pass/<sha>, written by scripts/land-check.sh when it passes): the
   gate runs the conventions test and the goldens that a partial test run skips.
Rule 5 has one narrow, logged exception: a red run passes when every test it failed is named by
a `Tests: <name>[, <name>] red-then-green` line in the message of a commit in the pushed range
(main's own range for --hosted-ci), so the commit that fixes the red test is not locked out by
it. The line is logged to stderr and to .git/red-ci-exceptions.log. A run whose failing tests
cannot be read from its log, or one test the range does not name, stays red.
Deletes always pass: re-tagging deletes the remote tag first (make release-gate RETAG=1).

  scripts/hooks/pre-push <remote> <url> < refs     the hook
  python3 scripts/release/push-check.py --hosted-ci [remote]   rule 5 alone (make act-check)
  python3 scripts/release/push-check.py --self-test  red and green cases on a fixture repo
"""

from __future__ import annotations

import importlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts/lib"))
sys.dont_write_bytecode = True
lib = importlib.import_module("push-lib")

ZERO = re.compile(r"^0+$")
HEAD = re.compile(r"^## \[(\d[^\]]*)\]", re.M)
MAIN = "refs/heads/main"
# Conclusions that are a pass, for a run and for a job.
GREEN = ("success", "skipped", "neutral")


def git(repo: Path, *args: str) -> tuple[int, str]:
    p = subprocess.run(["git", *args], cwd=repo, capture_output=True, text=True)
    return p.returncode, p.stdout.strip()


def top_section(text: str) -> tuple[str | None, str]:
    """The newest `## [x.y.z]` heading and its text, up to the next one."""
    for part in re.split(r"^(?=## \[)", text, flags=re.M):
        m = HEAD.match(part)
        if m:
            return m.group(1), part.strip()
    return None, ""


def section_at(repo: Path, sha: str, version: str) -> str | None:
    rc, text = git(repo, "show", f"{sha}:CHANGELOG.md")
    if rc != 0:
        return None
    for part in re.split(r"^(?=## \[)", text, flags=re.M):
        m = HEAD.match(part)
        if m and m.group(1) == version:
            return part.strip()
    return None


def peel(repo: Path, ref: str) -> str | None:
    rc, out = git(repo, "rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}")
    return out if rc == 0 and out else None


def remote_ref(repo: Path, remote: str, ref: str) -> str | None:
    """The commit `ref` names on the remote (peeled), None when absent or unreachable."""
    rc, out = git(repo, "ls-remote", remote, ref, f"{ref}^{{}}")
    if rc != 0 or not out:
        return None
    rows = dict(line.split("\t")[::-1] for line in out.splitlines())
    return rows.get(f"{ref}^{{}}") or rows.get(ref)


def record_dir(repo: Path, name: str = "release-gate") -> Path:
    _, common = git(repo, "rev-parse", "--git-common-dir")
    return (repo / common / name).resolve()


def never_started(repo: Path, run_id: object) -> bool:
    """Whether every job of the run that is not green was cancelled before any step started.

    A run's conclusion is `failure` as soon as one job is not green, also when GitHub cancelled
    that job for lack of a runner. Such a job tested nothing, so the run has no verdict. Anything
    unreadable (no job list, a job without a step list) keeps the run's own conclusion.
    """
    p = subprocess.run(
        ["gh", "run", "view", str(run_id), "--json", "jobs"],
        cwd=repo, capture_output=True, text=True, check=False,
    )  # fmt: skip
    try:
        jobs = json.loads(p.stdout)["jobs"] if p.returncode == 0 else None
    except (ValueError, KeyError, TypeError):
        jobs = None
    if not isinstance(jobs, list) or not all(isinstance(j, dict) for j in jobs):
        return False
    rest = [j for j in jobs if j.get("conclusion") not in GREEN]
    return bool(rest) and all(
        j.get("status") == "completed"
        and j.get("conclusion") == "cancelled"
        and j.get("steps") == []
        for j in rest
    )


def hosted_ci(
    repo: Path, remote: str, proof: set[str] | None = None
) -> tuple[list[str], list[str]]:
    """(refusals, warnings) from the hosted CI runs of the remote's current main commit."""
    sha = peel(repo, f"refs/remotes/{remote}/main")
    if sha is None:
        return [], [f"no {remote}/main to look up hosted CI for"]
    if shutil.which("gh") is None:
        return [], ["gh is not installed, hosted CI result not checked"]
    p = subprocess.run(
        ["gh", "run", "list", "--branch", "main", "--commit", sha,
         "--json", "name,conclusion,status,databaseId"],
        cwd=repo, capture_output=True, text=True, check=False,
    )  # fmt: skip
    try:
        runs = json.loads(p.stdout) if p.returncode == 0 else None
    except ValueError:
        runs = None
    if not isinstance(runs, list):
        return [], ["gh could not reach GitHub, hosted CI result not checked"]
    bad, pending, unstarted = [], [], []
    failed: dict[str, list[str]] = {}
    allow = {a.strip() for a in os.environ.get("TEST_ALLOW_RED_CI", "").split(",") if a.strip()}
    for r in runs:
        name = r.get("name") or "?"
        # Terminal means completed with a conclusion. Every other state (queued, waiting,
        # requested, pending, in_progress, a job no runner picked up, a state the host adds
        # later) is not a verdict yet, so it reads pending, never red.
        if r.get("status") != "completed" or not r.get("conclusion"):
            pending.append(name)
        elif r.get("conclusion") in GREEN:
            continue
        # A run the override names stays red, so the override keeps matching it.
        elif (
            "databaseId" in r
            and str(r["databaseId"]) not in allow
            and never_started(repo, r["databaseId"])
        ):
            unstarted.append(f"{name} ({r['databaseId']})")
        else:
            failed.setdefault(str(r.get("databaseId", "?")), []).append(name)
            bad.append(f"hosted CI job {name} {r.get('conclusion')} on {remote}/main {sha[:12]}")
    # A commit often has more than one run (its push and a manual full run), so the override
    # names each failed run it passes, comma-separated: every one must be named, and a named
    # id with no failed run behind it refuses too, so a stale list cannot pass a new failure.
    if failed and set(failed) == allow:
        jobs = ", ".join(f"{i}: {', '.join(failed[i])}" for i in sorted(failed))
        print(
            f"pre-push: !!! RED CI OVERRIDE: pushing over failed hosted run(s) on"
            f" {remote}/main {sha[:12]} ({jobs})",
            file=sys.stderr,
        )
        bad = []
    elif failed and proof and not allow and lib.run_proven(repo, list(failed), proof):
        jobs = ", ".join(f"{i}: {', '.join(failed[i])}" for i in sorted(failed))
        note = f"RED CI EXCEPTION: {remote}/main {sha[:12]} runs {jobs}, fixed by {sorted(proof)}"
        print(f"pre-push: !!! {note}", file=sys.stderr)
        with (record_dir(repo, "red-ci-exceptions.log")).open("a") as f:
            f.write(note + "\n")
        bad = []
    elif failed and allow:
        named = ", ".join(sorted(failed))
        given = ",".join(sorted(allow))
        bad.append(f"TEST_ALLOW_RED_CI={given} does not match the failed run(s) {named}")
    if pending and not os.environ.get("TEST_ALLOW_PENDING_CI"):
        bad.append(
            f"hosted CI still running on {remote}/main {sha[:12]} ({', '.join(pending)}),"
            " wait for it"
        )
    if unstarted and not os.environ.get("TEST_ALLOW_PENDING_CI"):
        bad.append(
            f"hosted CI has no verdict on {remote}/main {sha[:12]}: {', '.join(unstarted)} was"
            " cancelled before a step started (no runner), re-run it: gh run rerun <id> --failed"
        )
    if not runs:
        return bad, [f"no hosted CI run found for {remote}/main {sha[:12]}"]
    return bad, []


def touches_crates(repo: Path, remote: str, old: str, new: str) -> bool:
    """Whether the pushed range old..new changes a path under crates/ (a new ref: against main)."""
    base = old if not ZERO.match(old) and peel(repo, old) else ""
    if not base:
        main = peel(repo, f"refs/remotes/{remote}/main")
        rc, base = git(repo, "merge-base", main, new) if main else (1, "")
    if base:
        rc, out = git(repo, "diff", "--name-only", base, new, "--", "crates/")
    else:
        # A new ref with no common history: everything it holds is pushed.
        rc, out = git(repo, "ls-tree", "-r", "--name-only", new, "--", "crates/")
    return rc != 0 or bool(out)  # an unreadable range counts as touching: fail closed


def problems(repo: Path, remote: str, lines: list[str]) -> list[str]:
    pushed: dict[str, str] = {}
    for line in lines:
        parts = line.split()
        if len(parts) == 4 and not ZERO.match(parts[1]):
            pushed[parts[2]] = parts[1]
    bad = []
    main = pushed.get(MAIN)
    for line in lines:
        parts = line.split()
        ref = parts[2] if len(parts) == 4 else ""
        if not ref.startswith("refs/heads/") or ZERO.match(parts[1]):
            continue
        if (
            touches_crates(repo, remote, parts[3], parts[1])
            and not (record_dir(repo, "land-pass") / parts[1]).is_file()
        ):
            bad.append(
                f"{ref.removeprefix('refs/heads/')}: {parts[1][:12]} touches crates/ and has no"
                " land-pass record, run scripts/land-check.sh on it"
            )
    for ref, sha in pushed.items():
        if not ref.startswith("refs/tags/v"):
            continue
        commit = peel(repo, sha) or sha
        tag = ref.removeprefix("refs/tags/")
        rec = record_dir(repo) / commit
        lines_ = rec.read_text().splitlines() if rec.is_file() else []
        if f"tag {tag}" not in lines_ or not any(
            line.startswith("ci ") and line[3:].strip() for line in lines_
        ):
            bad.append(
                f"{tag}: {commit[:12]} has no release-gate pass record with a GitHub CI run,"
                " run make release-gate"
            )
        if main is None:
            bad.append(
                f"{tag}: pushed without main; make release-gate pushes both in one atomic"
                f" push: git push --atomic {remote} main {tag}"
            )
        elif main != commit:
            bad.append(f"{tag}: points at {commit[:12]}, not at the main pushed with it")
    if main is not None:
        if not any((record_dir(repo, d) / main).is_file() for d in ("act-pass", "release-gate")):
            bad.append(
                f"main: {main[:12]} has no CI pass record,"
                " run make act-check (or make release-gate)"
            )
        elif not any(
            (record_dir(repo, d) / main).is_file() for d in ("browser-pass", "release-gate")
        ):
            bad.append(
                f"main: {main[:12]} has no Linux browser pass record,"
                " run make browser-linux (make act-check runs it)"
            )
        _, text = git(repo, "show", f"{main}:CHANGELOG.md")
        version, section = top_section(text)
        if version is not None:
            ref = f"refs/tags/v{version}"
            if ref in pushed:
                if (peel(repo, pushed[ref]) or pushed[ref]) != main:
                    bad.append(f"main: v{version} is pushed with it but does not point at it")
            else:
                for where, commit in (
                    ("local", peel(repo, ref)),
                    (remote, remote_ref(repo, remote, ref)),
                ):
                    if commit and commit != main and section_at(repo, commit, version) != section:
                        bad.append(
                            f"main: CHANGELOG section {version} differs from the {where} tag"
                            f" v{version} ({commit[:12]}); re-tag with make release-gate"
                            f" VERSION={version} RETAG=1, never push them apart"
                        )
    return bad


def hosted_self_test() -> list[str]:
    fails = []
    with tempfile.TemporaryDirectory() as tmp:
        repo, bin_dir = Path(tmp, "repo"), Path(tmp, "bin")
        bin_dir.mkdir()
        git(Path(tmp), "init", "-q", "-b", "main", str(repo))
        git(repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty",
            "-m", "c")  # fmt: skip
        git(repo, "update-ref", "refs/remotes/origin/main", "HEAD")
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


def self_test() -> int:
    fails = []
    with tempfile.TemporaryDirectory() as tmp:
        env = {
            **os.environ,
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
        }
        os.environ.update(env)
        far, repo = Path(tmp, "far.git"), Path(tmp, "repo")
        git(Path(tmp), "init", "-q", "--bare", "-b", "main", str(far))
        git(Path(tmp), "init", "-q", "-b", "main", str(repo))
        for k, v in (
            ("user.name", "t"),
            ("user.email", "t@t"),
            ("core.hooksPath", "/dev/null"),
        ):
            git(repo, "config", k, v)
        git(repo, "remote", "add", "origin", str(far))

        def commit(log: str) -> str:
            (repo / "CHANGELOG.md").write_text(log)
            (repo / "n").write_text(str(len(log)) + log)
            git(repo, "add", "-A")
            git(repo, "commit", "-qm", "c")
            return git(repo, "rev-parse", "HEAD")[1]

        def check(name: str, want_red: bool, *refs: tuple[str, str]) -> None:
            lines = [f"x {sha} {ref} {'0' * 40}" for ref, sha in refs]
            got = problems(repo, "origin", lines)
            if bool(got) != want_red:
                fails.append(f"{name}: want {'red' if want_red else 'green'}, got {got}")

        def record(sha: str, ci: str = "https://ci/run/1") -> None:
            record_dir(repo).mkdir(exist_ok=True)
            (record_dir(repo) / sha).write_text(f"tag v1.0.0\nci {ci}\n")

        released = "# Changelog\n\n## [1.0.0]\n\n- a\n"
        a = commit(released)
        check("main without a CI pass record", True, (MAIN, a))
        record_dir(repo, "act-pass").mkdir()
        (record_dir(repo, "act-pass") / a).write_text("t\n")
        check("main with an act pass but no browser record", True, (MAIN, a))
        record_dir(repo, "browser-pass").mkdir()
        (record_dir(repo, "browser-pass") / a).write_text("t\n")
        check("main with an act pass and a browser record", False, (MAIN, a))
        (record_dir(repo, "act-pass") / a).unlink()
        check("main with a browser record only", True, (MAIN, a))
        (record_dir(repo, "browser-pass") / a).unlink()
        git(repo, "tag", "v1.0.0")
        check("tag without a pass record", True, (MAIN, a), ("refs/tags/v1.0.0", a))
        record(a, ci="")
        check("record without a CI run", True, (MAIN, a), ("refs/tags/v1.0.0", a))
        record(a)
        check(
            "atomic main and tag with a record",
            False,
            (MAIN, a),
            ("refs/tags/v1.0.0", a),
        )
        check("tag alone, remote main lacks it", True, ("refs/tags/v1.0.0", a))
        git(repo, "push", "-q", "--atomic", "origin", "main", "v1.0.0")
        check("tag alone, remote main contains it", True, ("refs/tags/v1.0.0", a))
        b = commit(released + "\n- fixed by hand\n")
        check("main with an edited released section, stale tag", True, (MAIN, b))
        git(repo, "tag", "-f", "v1.0.0", b)
        check("local tag moved, remote tag stale", True, (MAIN, b))
        record(b)
        check(
            "re-tag pushed atomically with main",
            False,
            (MAIN, b),
            ("refs/tags/v1.0.0", b),
        )
        check(
            "tag pushed with a main that does not contain it",
            True,
            (MAIN, a),
            ("refs/tags/v1.0.0", b),
        )
        c = commit(released + "\n- fixed by hand\n- later\n")
        check(
            "tag pushed with a main past it",
            True,
            (MAIN, c),
            ("refs/tags/v1.0.0", b),
        )
        git(repo, "reset", "-q", "--hard", b)
        if problems(repo, "origin", [f"(delete) {'0' * 40} refs/tags/v1.0.0 {a}"]):
            fails.append("delete of a remote tag: want green")
        git(repo, "push", "-q", "-f", "--atomic", "origin", "main", "v1.0.0")
        (repo / "other").write_text("x")
        git(repo, "add", "other")
        git(repo, "commit", "-qm", "d")
        d = git(repo, "rev-parse", "HEAD")[1]
        (record_dir(repo, "act-pass") / d).write_text("t\n")
        (record_dir(repo, "browser-pass") / d).write_text("t\n")
        check("main past its tag, section unchanged", False, (MAIN, d))
        e = commit(released + "\n- fixed by hand\n- again\n")
        check("main past its tag with section edits", True, (MAIN, e))
        fails += lib.land_pass_self_test(repo, problems, record_dir)
    fails += hosted_self_test() + lib.proof_self_test()
    for f in fails:
        print(f"push-check self-test: {f}", file=sys.stderr)
    print("push-check self-test: " + ("FAIL" if fails else "ok"))
    return 1 if fails else 0


def main(argv: list[str]) -> int:
    if argv[1:] == ["--self-test"]:
        return self_test()
    if len(argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    repo = Path(git(Path.cwd(), "rev-parse", "--show-toplevel")[1])
    if argv[1] == "--hosted-ci":
        rem = argv[2] if len(argv) > 2 else "origin"
        bad, warn = hosted_ci(repo, rem, lib.proven_tests(repo, f"refs/remotes/{rem}/main..HEAD"))
    else:
        lines = sys.stdin.read().splitlines()
        bad, warn = problems(repo, argv[1], lines), []
        if any(len(x.split()) == 4 and x.split()[2] == MAIN and not ZERO.match(x.split()[1])
               for x in lines):  # fmt: skip
            proof: set[str] = set()
            for x in lines:
                f = x.split()
                if len(f) == 4 and f[2] == MAIN and not ZERO.match(f[1]):
                    old = f[3] if not ZERO.match(f[3]) else f"refs/remotes/{argv[1]}/main"
                    proof |= lib.proven_tests(repo, f"{old}..{f[1]}")
            more, warn = hosted_ci(repo, argv[1], proof)
            bad += more
    for w in warn:
        print(f"pre-push: warning: {w}", file=sys.stderr)
    for b in bad:
        print(f"pre-push: {b}", file=sys.stderr)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
