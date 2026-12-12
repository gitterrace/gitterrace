# Benchmarks

gitterrace aims to stay quick on large repositories. The harness times it on a
pinned corpus, keeps the newest runs, named by date and CPU, and compares each
warm time with the previous run. The newest published run is under
[Results](#results), with the release it measured. A release is gated on
counted work, not on a timed run.

| Section | Covers |
| --- | --- |
| [What is measured](#what-is-measured) | The five measurements of a run |
| [Why these repositories](#why-these-repositories) | The pinned corpus and its clones |
| [Budgets](#budgets) | Targets per size class, memory, comparing runs, quiet machines, nightly runs |
| [Count in the gate, time when the machine is free](#count-in-the-gate-time-when-the-machine-is-free) | Counted work in the gate, and the regression report of timed runs |
| [Insights pages on a large history](#insights-pages-on-a-large-history) | Cold targets for the heavy pages |
| [Reproduce](#reproduce) | The commands |
| [Results](#results) | The newest run against its budgets |

## What is measured

Release build only. Every page metric is the median of the warm runs with
min and max. Cold is the first request after the index is ready, with the
OS file cache warmed by one untimed read of the repository. Warm is the runs
after it.

1. **Index build.** Seconds from process start until `/api/progress` leaves
   indexing (the index holds HEAD), from an empty cache, plus peak RSS sampled
   meanwhile and the size of the cache on disk. **Add to ready** is the seconds
   until it reports ready: the index build plus the warm-up, which renders the
   first pages before a visitor asks for them.
2. **Pages.** Time to first byte and full response for `/`, `/tree/HEAD`, a deep
   tree path, `/blob` of the largest file under the text limit, `/blame` of that
   file, `/log/HEAD`, `/commit` and `/diff` fragment of the newest commit,
   `/search` for a common identifier, `/refs`, and every `/stats` page. Every
   page must answer 200, with an empty config directory.
3. **Idle.** CPU percent over a window with no client, and again with one
   `/events` client open, which is the cost of the live watcher.
   - That window is four times as long and traced every 10 ms.
   - Each working tree scan in it counts at the cost of the cheapest one,
     because the same scan costs up to twice as much on the slower cores of an
     Apple Silicon laptop, and two scans per window would let the scheduler
     decide the gate.
   - The reading as taken and each scan's CPU are kept beside it.
4. **Memory.** RSS after the index is ready and after every page, then the dirty
   footprint (`footprint` on macOS, `Private_Dirty` on Linux) after the idle
   release, and that of a just-started server.
5. **Export.** `git terrace export` time and output size, on every repository,
   written to `export-<repo>` under the clone directory and removed after.

## Why these repositories

Each is pinned to one commit in `tests/bench/corpus.toml`, so a re-run and two
binaries measure the same history. This repository is a working checkout at a
release tag, never at a moving HEAD.

<!-- BEGIN GENERATED: corpus -->
- [**control**](https://github.com/gitterrace/gitterrace): this repository, the floor.
- [**git**](https://github.com/git/git): medium, long-lived, a classic reference.
- [**rust**](https://github.com/rust-lang/rust): huge history, many files and contributors.
- [**linux**](https://github.com/torvalds/linux): the extreme, opt-in (`make bench LARGE=1`), about 30 GB.

<!-- END GENERATED: corpus -->

Clones are blobless fetches of the pinned sha, kept in `$GITTERRACE_BENCH_DIR`
(default `~/.cache/gitterrace-bench`). The harness refuses to clone when free
disk is under the corpus `need_gb`.

## Budgets

Each size class has a target per metric in the corpus file: the first measured
run plus headroom, except the product goals: the warm page, idle CPU and the
huge index. The time to ready holds the index budget until
a run calibrates it. An index time, time to ready or memory over budget fails
the run. Any other metric over budget fails it only with `BENCH_STRICT=1`.

### Memory

The memory budget (`rss_mb`, shown as peak memory) gates physical footprint,
not RSS: macOS `phys_footprint`, on Linux the larger of `RssAnon` and private
dirty pages. RSS is recorded beside it. Peak memory is the largest of the
server's footprint during the index build, the index child's footprint
(`peak_child_footprint_mb` in the index result) and the server's footprint after
the pages. The index build runs in a child process, so a measure without the
child leaves the build out. The server's own footprint includes the warm-up,
which runs before the repository turns ready. A run from before the child was
recorded measured something else, so the comparison table calls its peak memory
a new measure and never puts a percentage on it.

### Comparing runs

The comparison table sets each repo against the newest earlier kept run that
measured it, and names that run in the change column. A memory sample under
25% of the median of the repo's other recorded runs is a missed sample. The
report marks it invalid, names it, and compares against the newest valid run
instead. The result file keeps it.

<!-- BEGIN GENERATED: budgets -->
| Class | Warm ms | Cold ms | Index s | Ready s | Idle CPU % | Peak MB | Idle MB | Export s |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| small | 300 | 1500 | 30 | 30 | 1 | 500 | 48 | 60 |
| medium | 300 | 3000 | 300 | 300 | 1 | 1500 | 48 | 300 |
| large | 300 | 10000 | 2400 | 2400 | 1 | 6000 | 48 | - |
| huge | 500 | 20000 | 600 | 600 | 1 | 8000 | 48 | - |

A published run takes the median of 5 warm runs and idles over a 60 s window.
The newest 3 runs are kept.

<!-- END GENERATED: budgets -->

Serving memory does not grow with the history: once the index is ready, idle
footprint stays within `footprint_idle_mb` of a just-started server (the cache
budget `resources.cache_mb` plus a margin), on every size and after every
insights page. A peak during the index build is fine. `make memory-check`
measures it on a real clone.

### Quiet machine

Runs are made on a quiet machine: the harness waits for it to settle, and
`make docs-check` refuses results from a busy one. Quiet means three things:

- The 1-minute load average stays under half the core count, which misses a
  single busy process on a many-core machine.
- So no process outside the harness's own tree uses more than 15% of a core,
  and all of them together stay under 50%, for 20 seconds before each timed
  phase. The same CPU is sampled during each phase and the worst reading is
  stored, and `make docs-check` refuses a phase that saw more.
- Last, the run refuses to start while Docker, a VM or a booted iOS simulator
  is running, unless `bench-run.py --allow-noise` is given, which is recorded
  and which `make docs-check` refuses for a published run.

Runs from before harness 5 recorded no foreign CPU and are reported as
unchecked. A published run is made by hand on a quiet machine, on one commit.
Releases do not wait for one, so the newest run can be older than the newest
release.

### Unattended nightly runs

A nightly run is opportunistic.

- It starts only when the keyboard and mouse sat untouched for 10 minutes and
  the load average is under the limit, and a missing idle reading counts as
  busy.
- A run that saw foreign CPU over budget, or that measured an idle window again
  and still read busy, is dropped whole as no-data, never published and never
  compared. A clean run earlier the same day is kept.
- After 3 nights in a row without a clean run the next start prints a warning.

The rules are `scripts/bench/bench-night-lib.py`, with its self-test.

A bench never pauses or reconfigures anything on the machine. To get a quiet
one, reboot and start the bench before anything else runs.
`scripts/bench/bench-idle-check.py` reads the 1-minute load average and the CPU
idle share over a 30 second window, and refuses to start (exit 1, with the
reasons) unless the load is under a quarter of the core count and the machine
is at least 95% idle. A missing reading counts as busy. It has a self-test
on fake readings.

### Count in the gate, time when the machine is free

A clock moves with the machine, the other processes on it and the day, so a
release cannot wait on one. The release gate holds performance with counted
work: `make work-check` runs the export and the objects pages on fixture
repositories at three sizes and compares what they read and scan (objects,
link-scan steps, pages) with a stored baseline and with how that work grows
with pages and page size. The count is the same on every machine and every
run, so a regression fails the gate for the change that made it. These are
the numbers of the release, read from the stored baseline:

<!-- BEGIN GENERATED: work -->
| Case | Objects read | Pages rendered | Bytes scanned | Link-scan steps |
| --- | --- | --- | --- | --- |
| links-1x | 0 | 0 | 17887 | 71891 |
| links-2x | 0 | 0 | 35851 | 144090 |
| links-4x | 0 | 0 | 72008 | 289404 |
| pages-24 | 103 | 82 | 5605248 | 12275312 |
| pages-72 | 295 | 178 | 13302557 | 29037427 |
| pages-8 | 39 | 50 | 2973830 | 6543443 |

<!-- END GENERATED: work -->

Timed benches inform and do not decide: `make bench` is run when the machine
is free, and its records are kept and compared. `make release-gate` runs `bench-match-check.py` and
`bench-report.py --regress` as informational steps. They print what they find
and never fail the gate, and a release is not held for a missing or older
record. The rest of this section describes what `bench-report.py --regress`
reports.

### The regression report

`bench-report.py --regress` compares the newest run with the newest run of the
previous release (a pre-release run never moves the bar, `--against <run>`
names another), per repo, per budget metric and per page, cold and warm. It
never widens its band to let a run pass.

#### When a run stays valid

A run stays valid for HEAD while every path changed since its commit is inert:
docs, scripts, tests, `static/`, `xtask/` and the workflow files. Any Rust
outside tests and `xtask/`, a manifest, a lockfile or a template refuses and
names the path, so a browser fix never costs a re-run. The table is `scripts/bench/bench-inert-lib.py`, its
self-test `scripts/lint/bench-inert-check.py`. The hosted CI run is the last
step of the gate, and nothing but the push waits on it.

#### What counts as a change

- A different machine label means no comparison and a refusal. Numbers from two
  machines prove nothing.
- A change counts only beyond the larger of a floor per kind of metric and the
  spread (min to max) of the two runs' own samples. Floors: 5% and 0.05 s for
  seconds, 5% and 0.5 ms for page timings (10% under 5 ms, where one wakeup
  dominates), 5% and 1 MB for memory, 10% and 0.1 points for idle CPU. The
  table is `NOISE` in `scripts/bench/bench-regress-lib.py`, with the reason for
  each value.
- A metric the older harness did not record is reported as unmeasured and does
  not refuse. One the newest run lost refuses. Improvements are reported too.
- Idle CPU from a scan-counted `/events` window is never compared with a plain
  one. Such a pair is unmeasured and refuses, so the baseline release is
  benched again with the same harness.

### Insights pages on a large history

The pages that read every change of every file have a cold target for the first
request after the index is ready. Hotspots and ownership hold at most 1.5 times
the time of building them in memory. Languages has an absolute goal. The
targets:

<!-- BEGIN GENERATED: gates -->
| Repository | Page | Target (ms) |
| --- | --- | --- |
| rust | languages | 66 |
| rust | hotspots-all | 230 |
| rust | hotspots-1y | 300 |
| rust | hotspots-90d | 300 |
| rust | ownership-all | 115 |
| rust | ownership-1y | 115 |
| rust | overview | 300 |
| rust | stats-overview | 300 |
| rust | contributors | 300 |
| linux | hotspots-1y | 300 |
| linux | hotspots-90d | 300 |
| linux | overview | 300 |
| linux | stats-overview | 300 |
| linux | contributors | 300 |

<!-- END GENERATED: gates -->

The warm-up builds the languages chain and renders the page before the
repository turns ready, so the first request is a memo hit. The walk's cost
sits in the warm-up, and `the_first_page_after_ready_is_served_from_the_warm_up`
fails on a render or a chain walk after ready. The server renders these pages
right after the index is ready, so a visitor gets them from memory.
`make speed-check` measures them on the rust and linux clones and fails on a
page over its target. The overview, statistics, contributors and hotspot period
pages are rendered before the repository turns ready, so their target is a
memory hit's, 300 ms.

### Commit search with the message column

`index.has_messages` keeps every commit message in the index, so a commit
search reads a column instead of walking git. The cache grows and turning it on
takes one pass: both are in the results above.

## Reproduce

```sh
make bench          # control, git, rust: network and about 20 GB of disk
make bench LARGE=1  # adds linux
make bench-ci TAG=v0.2.5  # a release: the binary its run built, tag checked out
make bench-report   # rewrite the results block from the newest run
make gc BENCH=1     # prune clones unused for 7 days, the newest stays (DRY=1 only reports)
```

`make check` runs only `bench-guard`, a smoke run on a tiny repository.

Each run names the commit it measured, from `--version`. A `-dirty` build is
never published: `bench-report --check` refuses it. The JSON keeps the commit in
`machine.commit` and a `dirty` flag.

## Results

The newest run against its budgets. The numbers of each kept run are in
[tests/bench/results](../tests/bench/results/), and `make bench-report` draws
their charts and pages there.

<!-- BEGIN GENERATED: results -->
Run 2026-11-25 on Apple M1 Max, 10 cores, 64 GB RAM, 4.0 TB SSD disk, macOS
26.6.2 (arm64). gitterrace v0.2.1-e2587e5, git version 2.54.0 (Apple Git-157).
Measured on a quiet machine.

| Repo | Metric | Value | Budget | Status | Change against an earlier run |
| --- | --- | --- | --- | --- | --- |
| control | index build | 0.5 s (0.4 to 0.7) | 30 s | pass | unchanged (vs 2026-11-23) |
| control | warm page | 2 ms | 300 ms | pass | 8% slower (vs 2026-11-23) |
| control | cold page | 53 ms (3 to 54) | 1500 ms | pass | 76% slower (vs 2026-11-23) |
| control | peak memory | 49 MB | 500 MB | pass | 55% less memory (vs 2026-11-23) |
| control | export | 31.4 s (30.6 to 31.4) | 60 s | pass | 5% faster (vs 2026-11-23) |
| git | index build | 12.7 s (12.3 to 13.0) | 300 s | pass | 20% slower (vs 2026-11-23) |
| git | warm page | 13 ms | 300 ms | pass | 2% faster (vs 2026-11-23) |
| git | cold page | 2416 ms (2414 to 2434) | 3000 ms | pass | 1% slower (vs 2026-11-23) |
| git | peak memory | 390 MB | 1500 MB | pass | 2% less memory (vs 2026-11-23) |
| git | export | 25.8 s (25.2 to 25.8) | 300 s | pass | 2% faster (vs 2026-11-23) |
| rust | index build | 111.2 s (101.1 to 124.8) | 2400 s | pass | 35% slower (vs 2026-11-23) |
| rust | warm page | 31 ms | 300 ms | pass | 4% slower (vs 2026-11-23) |
| rust | cold page | 1466 ms (1455 to 1495) | 10000 ms | pass | 2% faster (vs 2026-11-23) |
| rust | peak memory | 917 MB | 6000 MB | pass | 3% less memory (vs 2026-11-23) |

<!-- END GENERATED: results -->
