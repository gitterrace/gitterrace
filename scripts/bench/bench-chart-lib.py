#!/usr/bin/env python3
"""Constants, number formatting, run normalizing and chart rendering for
scripts/bench/bench-report.py. Imported, not run.
"""

from __future__ import annotations

import importlib
import json
import re
import statistics
import sys
from html import escape
from pathlib import Path
from typing import Any

Json = dict[str, Any]

bl = importlib.import_module("bench-lib")

ROOT = Path(__file__).resolve().parents[2]
DOC = ROOT / "docs/benchmarks.md"
DOCS = ROOT / "docs"
CORPUS = ROOT / "tests/bench/corpus.toml"
RESULTS = ROOT / "tests/bench/results"
BEGIN, END = "<!-- BEGIN GENERATED: results -->", "<!-- END GENERATED: results -->"
# Result files are <date>-<machine label>.json. The label comes from the CPU, never the host.
NAME = re.compile(r"\d{4}-\d{2}-\d{2}-[a-z0-9-]+\.json")
# The newest run and the runs it is compared with. Each repo is compared with the newest kept
# earlier run that measured it, so a repo missing from the run before keeps a baseline here.
# Older runs live in git history.
KEEP = 3
# Floats are rounded to this many decimals, so diffs between runs stay readable.
DECIMALS = 2

# metric key -> (title, unit, value format)
METRICS = {
    "page_warm_ms": ("Warm page, slowest median", "ms", "{:.0f}"),
    "page_cold_ms": ("Cold page, slowest", "ms", "{:.0f}"),
    "index_secs": ("Index build", "s", "{:.1f}"),
    "ready_secs": ("Add to ready", "s", "{:.1f}"),
    "idle_cpu_pct": ("Idle CPU, worse of plain and /events client", "%", "{:.2f}"),
    "rss_mb": ("Peak memory (server or index child, physical footprint)", "MB", "{:.0f}"),
    "footprint_idle_mb": ("Idle footprint above a fresh server", "MB", "{:.0f}"),
    "export_secs": ("Export", "s", "{:.1f}"),
}
# metric key -> result fields it reads, dotted. The gate takes the max of the listed fields,
# and the bench-report self-test fails when one of them can go over budget unnoticed.
SOURCES = {
    "idle_cpu_pct": ("idle.cpu_pct", "idle.cpu_pct_events_client"),
    # Physical footprint, not RSS: clean mapped pack files are left out, the system can take
    # them back. RSS is still recorded beside it (index.peak_rss_mb). The index build runs in a
    # child process, so its peak counts as well.
    "rss_mb": (
        "index.peak_footprint_mb",
        "index.peak_child_footprint_mb",
        "memory.footprint_after_pages_mb",
    ),
}
# A run recorded the index child's footprint when index.<this> is present. Peak memory of a run
# without it is a different measure and is never compared with one that has it.
CHILD_FIELD = "peak_child_footprint_mb"
# What the child's peak is ("rss", "hwm", "sample"): peaks of two kinds are no one measure.
CHILD_KIND = "peak_child_kind"
# A run counted each /events window's working tree scans at their own cost when idle.<this> is
# present (bench-scan-lib). Its idle CPU is never compared with a plain window's.
SCAN_FIELD = "events_scan_ms"
SHORT = {
    "page_warm_ms": "warm page",
    "page_cold_ms": "cold page",
    "index_secs": "index build",
    "ready_secs": "add to ready",
    "idle_cpu_pct": "idle CPU",
    "rss_mb": "peak memory",
    "footprint_idle_mb": "idle footprint above a fresh server",
    "export_secs": "export",
}
# Schwarzwald-style calm tones per scheme: (ok bar, over bar, text).
PALETTE = {
    "light": ("#5f8a6e", "#b5654a", "#2b2b2b"),
    "dark": ("#8fb89c", "#d98b72", "#e6e6e6"),
}


def ms(x: float) -> str:
    return f"{x / 1000:.2f} s" if x >= 1000 else f"{x:.0f} ms"


def num(key: str, v: float) -> str:
    return METRICS[key][2].format(v)


def fmt(key: str, v: float) -> str:
    return f"{num(key, v)} {METRICS[key][1]}"


# Corpus -------------------------------------------------------------------------------------


def corpus_repos() -> list[dict[str, Any]]:
    """The [[repo]] tables of corpus.toml, in corpus order."""
    return bl.parse_toml(CORPUS.read_text())["repo"]


def corpus() -> list[tuple[str, str, str]]:
    """(name, source page, why) per repo, from corpus.toml so the doc list can't drift."""
    repos = corpus_repos()
    for r in repos:
        if not r.get("url") or not r.get("why"):
            sys.exit(f"tests/bench/corpus.toml: repo {r.get('name')} needs a url and a why")
        if errs := importlib.import_module("bench-pin-lib").pin_errors(r):
            sys.exit("tests/bench/corpus.toml: " + "; ".join(errs))
    return [(r["name"], re.sub(r"\.git$", "", r["url"]), r["why"]) for r in repos]


def corpus_list() -> str:
    return "\n".join(f"- [**{n}**]({u}): {w}" for n, u, w in corpus()) + "\n"


# Result files -------------------------------------------------------------------------------


def rounded(v: Any) -> Any:
    if isinstance(v, float):
        return round(v, DECIMALS)
    if isinstance(v, dict):
        return {k: rounded(x) for k, x in v.items()}
    if isinstance(v, list):
        return [rounded(x) for x in v]
    return v


def os_label(os_name: str) -> str:
    """Old runs recorded the Darwin kernel. Darwin N is macOS N + 1 from macOS 26 on."""
    m = re.fullmatch(r"Darwin (\d+)\.\d+\.\d+", os_name)
    return f"macOS {int(m.group(1)) + 1}" if m and int(m.group(1)) >= 25 else os_name


def label_of(cpu: str, arch: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", cpu.lower()).strip("-") or arch


def normalize(run: Json) -> Json:
    """The published form of a run: no hostname, a date, repos in corpus order, rounded floats.

    Applies to old runs too, so a file from before this format converts without re-measuring."""
    run = json.loads(json.dumps(run))
    m = run["machine"]
    m.pop("host", None)
    m["os"] = os_label(m["os"])
    m["label"] = m.get("label") or label_of(m["cpu"], m.get("arch", ""))
    run["when"] = run["when"][:10]
    order = [r["name"] for r in corpus_repos()]
    repos = run["repos"]
    run["repos"] = {
        n: repos[n] for n in sorted(repos, key=lambda n: (order.index(n) if n in order else 99, n))
    }
    for r in run["repos"].values():
        peak_memory(r)
    return rounded(run)


def peak_memory(r: Json) -> None:
    """Peak memory is the largest of the recorded SOURCES fields, so a run recorded before the
    index child was a source reads the same as one judged after."""
    b = r.get("budget", {}).get("rss_mb")
    seen = []
    for dotted in SOURCES["rss_mb"]:
        top, leaf = dotted.split(".")
        if (v := r.get(top, {}).get(leaf)) is not None:
            seen.append(v)
    if b and seen:
        b["value"] = max(seen)
        b["status"] = "pass" if b["value"] <= b["limit"] else "over"


# The index peaks, each one sample per server start: a short index ends between two reads of
# the sampler, so one start reads anywhere in a wide range. Each is the median of its rounds.
PEAK_FIELDS = ("peak_footprint_mb", "peak_child_footprint_mb", "peak_rss_mb")


def median_peaks(index: Json, rounds: list[Json]) -> None:
    """Sets each PEAK_FIELDS value of `index` to the median of its cold rounds (each a dict of
    the same fields, the first round included) and keeps the rounds beside it as <field>s."""
    for f in PEAK_FIELDS:
        xs = [r[f] for r in rounds if r.get(f) is not None]
        if xs:
            index[f] = statistics.median(xs)
            index[f.removesuffix("_mb") + "_samples"] = xs


def dumps(run: Json) -> str:
    """Sorted keys, corpus order for the repos map, one line per metric (objects four levels
    down stay on one line), so a run is a few hundred lines and still diffs per metric."""

    def emit(v: Any, depth: int, keep_order: bool = False) -> str:
        if depth >= 4 or not isinstance(v, dict) or not v:
            return json.dumps(v, sort_keys=True)
        pad = " " * (depth + 1)
        items = v.items() if keep_order else sorted(v.items())
        body = ",\n".join(
            f"{pad}{json.dumps(k)}: {emit(x, depth + 1, depth == 0 and k == 'repos')}"
            for k, x in items
        )
        return "{\n" + body + "\n" + " " * depth + "}"

    return emit(run, 0) + "\n"


def run_name(run: Json) -> str:
    return f"{run['when'][:10]}-{run['machine']['label']}"


def runs() -> list[Path]:
    return sorted(RESULTS.glob("*.json"))


def load(path: Path) -> Json:
    return json.loads(path.read_text())


# Charts -------------------------------------------------------------------------------------


# Words for a change, so the table never relies on colour or arrows: (lower, higher).
DIRECTION = {
    "page_warm_ms": ("faster", "slower"),
    "page_cold_ms": ("faster", "slower"),
    "index_secs": ("faster", "slower"),
    "ready_secs": ("faster", "slower"),
    "export_secs": ("faster", "slower"),
    "idle_cpu_pct": ("less CPU", "more CPU"),
    "rss_mb": ("less memory", "more memory"),
    "footprint_idle_mb": ("less memory", "more memory"),
}


def comparable(key: str, old: Json, new: Json) -> bool:
    """Whether a repo's metric in two runs is the same measure."""
    if key == "idle_cpu_pct":
        return (SCAN_FIELD in old.get("idle", {})) == (SCAN_FIELD in new.get("idle", {}))
    if key != "rss_mb":
        return True
    if (CHILD_FIELD in old["index"]) != (CHILD_FIELD in new["index"]):
        return False
    return old["index"].get(CHILD_KIND) == new["index"].get(CHILD_KIND)


# Memory metrics where a missed sample reads far too low. A run under this share of the median
# of the repo's other recorded runs is refused as a baseline, never deleted.
COLLAPSE_KEYS = ("rss_mb", "footprint_idle_mb")
COLLAPSE_SHARE = 0.25
COLLAPSE_MIN_OTHERS = 2


def collapsed(key: str, name: str, run: Json, earlier: list[Json], repo: Json) -> bool:
    """Whether the run's sample of the metric is far below the median of the repo's other
    recorded runs (the earlier ones and the current one), so it is a missed sample."""
    if key not in COLLAPSE_KEYS:
        return False
    r = run["repos"].get(name)
    if not r or key not in r["budget"]:
        return False
    others = [
        o["repos"][name]["budget"][key]["value"]
        for o in earlier
        if o is not run and name in o["repos"] and key in o["repos"][name]["budget"]
    ] + [repo["budget"][key]["value"]]
    if len(others) < COLLAPSE_MIN_OTHERS:
        return False
    return r["budget"][key]["value"] < COLLAPSE_SHARE * statistics.median(others)


def invalid_samples(cur: Json, earlier: list[Json]) -> list[str]:
    """One line per refused sample, naming the run, repo and metric."""
    out = []
    for run in earlier:
        for n, r in cur["repos"].items():
            for k in COLLAPSE_KEYS:
                if collapsed(k, n, run, earlier, r):
                    v = run["repos"][n]["budget"][k]["value"]
                    out.append(f"{run['when'][:10]} {n} {k} ({v:.1f} MB)")
    return out


def previous(earlier: list[Json], name: str, key: str, repo: Json) -> tuple[Json, Json] | None:
    """The newest earlier run (oldest first in the list) that measured the repo's metric the
    same way, with its budget entry."""
    for run in reversed(earlier):
        r = run["repos"].get(name)
        if (
            r
            and key in r["budget"]
            and comparable(key, r, repo)
            and not collapsed(key, name, run, earlier, repo)
        ):
            return run, r["budget"][key]
    return None


def chart(key: str, repos: Json, scheme: str, earlier: list[Json] | None = None) -> str | None:
    """Bars against the budget line. With earlier runs, a hollow marker shows the value of the
    newest one that measured the repo."""
    title, unit, _ = METRICS[key]
    ok, over, ink = PALETTE[scheme]
    rows = [(n, r["budget"][key]) for n, r in repos.items() if key in r["budget"]]
    if not rows:
        return None
    before: dict[str, tuple[str, float]] = {}
    for n, r in repos.items():
        if got := previous(earlier or [], n, key, r):
            before[n] = (got[0]["when"][:10], got[1]["value"])
    top = max(max(b["value"], b["limit"], before.get(n, ("", 0))[1]) for n, b in rows) * 1.08
    top = top or 1
    lx, bx, bw, rh, pad = 8, 84, 380, 34, 30
    w, h = 640, pad + rh * len(rows) + 22
    font = f'fill="{ink}" font-family="sans-serif"'
    s = [
        f'<svg xmlns="http://www.w3.org/2000/svg" role="img" viewBox="0 0 {w} {h}" width="{w}" '
        f'height="{h}" aria-label="{escape(title)} per repository against its budget">',
        f"<title>{escape(title)} ({unit}) against budget</title>",
        f'<text x="{lx}" y="16" {font} font-size="13" font-weight="600">'
        f"{escape(title)} ({unit})</text>",
    ]
    for i, (n, b) in enumerate(rows):
        y = pad + i * rh
        passed = b["status"] == "pass"
        bar = max(bw * b["value"] / top, 1.5)
        lim = bw * b["limit"] / top
        s += [
            f'<text x="{lx}" y="{y + 17}" {font} font-size="12">{escape(n)}</text>',
            f'<rect x="{bx}" y="{y + 4}" width="{bar:.1f}" height="18" rx="2" '
            f'fill="{ok if passed else over}"/>',
            f'<line x1="{bx + lim:.1f}" y1="{y}" x2="{bx + lim:.1f}" y2="{y + 26}" '
            f'stroke="{ink}" stroke-width="1.5" stroke-dasharray="3 2"/>',
            f'<text x="{bx + bw + 14}" y="{y + 17}" {font} font-size="12">'
            f"{num(key, b['value'])} of {b['limit']}{'' if passed else ' (over)'}</text>",
        ]
        if "min" in b and b["max"] > b["min"]:
            x1, x2 = bx + bw * b["min"] / top, bx + bw * b["max"] / top
            s.append(
                f'<path d="M{x1:.1f} {y + 13}H{x2:.1f}M{x1:.1f} {y + 9}V{y + 17}'
                f'M{x2:.1f} {y + 9}V{y + 17}" stroke="{ink}" stroke-width="1" fill="none">'
                f"<title>spread {num(key, b['min'])} to {num(key, b['max'])}</title></path>"
            )
        if n in before:
            x = bx + bw * before[n][1] / top
            s.append(
                f'<rect x="{x - 2:.1f}" y="{y + 1}" width="4" height="24" fill="none" '
                f'stroke="{ink}" stroke-width="1.5"><title>run of '
                f"{before[n][0]}: {num(key, before[n][1])}</title></rect>"
            )
    s.append(
        f'<text x="{bx}" y="{h - 6}" {font} font-size="11" opacity="0.7">'
        "dashed line: budget"
        + ("    whisker: min to max" if any("min" in b for _, b in rows) else "")
        + ("    hollow marker: earlier run" if before else "")
        + "</text></svg>"
    )
    return "\n".join(s) + "\n"


def charts(run: Json, earlier: list[Json] | None = None) -> dict[str, str]:
    """File name -> SVG for one run, light and dark per metric, marking the earlier runs' values."""
    out: dict[str, str] = {}
    for key in METRICS:
        for scheme, suffix in (("light", ""), ("dark", "-dark")):
            svg = chart(key, run["repos"], scheme, earlier)
            if svg:
                out[f"{key}{suffix}.svg"] = svg
    return out


def picture(run: Json, key: str, d: str | None = None) -> list[str]:
    """A light and dark chart. d is the chart folder relative to the page that shows it."""
    d = f"../tests/bench/results/{run_name(run)}" if d is None else d
    title = METRICS[key][0]
    return [
        "<picture>",
        f'<source media="(prefers-color-scheme: dark)" srcset="{d}/{key}-dark.svg">',
        f'<img alt="{escape(title)} per repository against its budget" src="{d}/{key}.svg">',
        "</picture>",
        "",
    ]


def by_page(run: Json) -> list[str]:
    """Warm median per page kind across repositories: the same page compared with itself. The
    headline is each repo's slowest page, which is a different page from repo to repo."""
    repos = run["repos"]
    kinds = list(dict.fromkeys(k for r in repos.values() for k in r["pages"]))
    if not kinds:
        return []
    L = [
        "Warm page time per page kind (median), so each column compares one page:",
        "",
        "| Page | " + " | ".join(repos) + " |",
        "| --- |" + " --- |" * len(repos),
    ]
    for k in kinds:
        cells = [
            ms(r["pages"][k]["warm_total_ms"]["median"]) if k in r["pages"] else "-"
            for r in repos.values()
        ]
        L.append(f"| {k} | " + " | ".join(cells) + " |")
    return L + [""]


def kind_test() -> None:
    """A child peak of kind rss is no measure to set against one of kind hwm: refused as a new
    measure. The same kind compares."""
    versus = importlib.import_module("bench-doc-lib").versus

    def run(when: str, value: int, kind: str) -> Json:
        index = {CHILD_FIELD: 1.0, CHILD_KIND: kind}
        return {
            "when": when,
            "repos": {"a": {"index": index, "budget": {"rss_mb": {"value": value}}}},
        }

    for was, now, want in (("rss", "hwm", "new measure"), ("rss", "rss", "50% more memory")):
        got = versus(
            "rss_mb", "a", run("2026-01-02", 150, now)["repos"]["a"], [run("2026-01-01", 100, was)]
        )[2]
        if not got.startswith(want):
            sys.exit(f"bench-report self-test failed: {was} against {now} read {got}")


def slowest_page_test(br: Any) -> None:
    """The page budget names the page that set it, and the per-page table puts one page kind
    of every repo on one row, so a reader compares a page with the same page."""
    kind_test()
    pg = lambda w: {"warm_total_ms": {"median": w}, "cold": {"total_ms": 1}}  # noqa: E731
    res: Json = {
        "class": "c",
        "pages": {"blame": pg(90), "diff": pg(10)},
        "index": {
            "secs": 1,
            "peak_rss_mb": 1,
            "peak_footprint_mb": 1,
            "peak_child_footprint_mb": 1,
        },
        "idle": {"cpu_pct": 0.1, "cpu_pct_events_client": 0.1},
        "memory": {"rss_after_pages_mb": 1, "footprint_after_pages_mb": 1},
    }
    got = br.judge(res, {"c": {"page_warm_ms": 300}})["page_warm_ms"].get("page")
    if got != "blame":
        sys.exit(f"bench-report self-test failed: the slowest page reads {got}")
    other = {**res, "pages": {"blame": pg(5), "diff": pg(70)}}
    table = by_page({"repos": {"a": res, "b": other}})
    if "| blame | 90 ms | 5 ms |" not in table or "| diff | 10 ms | 70 ms |" not in table:
        sys.exit(f"bench-report self-test failed: per-page rows {table}")
