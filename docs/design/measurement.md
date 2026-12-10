# Performance measurement

How gitterrace decides that a change made it slower, and what a release
publishes about speed.

## Problem

The timed bench (`docs/benchmarks.md`) needs a machine that is quiet for
minutes: load under half the cores, no foreign process over 15% of a core, no
VM, nobody at the keyboard. On a shared laptop that is rarely true, so the
published run is rare, nightly runs are dropped as no-data, and the release
gate treats the timed numbers as `@info`. The only hard performance gate is
`make work-check`, which counts objects read and link-scan steps. It is exact,
but it sees only the export and the objects pages. A slowdown in blame, diff,
search, the index build or an insights table passes it.

Wall time answers "does it feel instant", and that stays the product goal. It
is the wrong number to gate on, because the machine, not the change, decides it.

## What a good gate number is

1. Deterministic: the same commit gives the same number on any machine to
   within a fraction of a percent, with the machine busy or not.
2. Broad: it covers the code paths users wait on, not a hand-picked few.
3. Attributable: a red names the function that grew.
4. Cheap enough to run on every release candidate, and published with it.
5. Honest about what it does not see: I/O, cache misses, allocator and
   scheduler effects.

## Options

### A. Counted work only (today)

Hand-placed counters in the code (`gitterrace-types/src/work.rs`).

- Pro: exact, free to run, runs on macOS arm64 and every runner, already a hard
  gate with scaling bands that catch super-linear growth.
- Con: covers only what someone instrumented. Each counter is a claim about
  what matters, and a regression elsewhere is invisible. Counters sit in
  production code. A counter measures the algorithm, not the cost of a step.

Keep it. It is the right tool for scaling shape. It is not enough as the only
tool.

### B. Instruction counts with cachegrind or callgrind

Run a fixed scenario on the release binary under the tool, read the total
instructions (`Ir`), and compare with the previous release.

- Pro: whole program, no instrumentation, deterministic to about 0.1% on a
  single thread, no idle machine needed, per-function attribution through
  callgrind output, so a red names the symbol.
- Con: Valgrind does not run on macOS arm64 (no support for current macOS
  releases on Apple Silicon). It must run on Linux, so the baseline is a Linux
  x86_64 number, and the Mac release machine cannot produce it locally. It is
  20 to 50 times slower than native, so the scenarios must be small. It counts
  instructions, not time: it misses memory stalls, syscalls and I/O (cachegrind
  can add a simulated cache model, which helps but is a model). Async runtimes
  and threads: Valgrind serializes threads, which keeps counts stable only if
  the scenario is single-threaded or the thread interleaving does not change
  work. The server is async and multi-threaded, so scenarios call library
  entry points or a single-threaded CLI path (`export`, an index build with
  one worker), not the live server.

### C. iai-callgrind as the harness

A Rust crate that runs benchmark functions under callgrind and compares with a
stored baseline, with a regression limit per event.

- Pro: the harness, baseline storage and limits exist and are maintained, and
  benchmarks are ordinary Rust functions over fixture repositories. Setup can be
  excluded from the count.
- Con: another dev dependency and a version-matched `iai-callgrind-runner`
  binary, Linux only in practice, and it benchmarks library functions, not the
  shipped binary end to end. A thin runner of gitterrace's own over `valgrind
  --tool=callgrind` on the release binary is smaller to own and measures what
  ships, at the cost of writing the comparison and output parsing (a small,
  stable text format). The trade is dependency and convenience against
  measuring the shipped artifact.

### D. Hardware performance counters (perf, the macOS profiler)

- Linux `perf stat -e instructions:u`: native speed, no 20x slowdown, counts a
  real multi-threaded run. Needs a runner that exposes the PMU. Hosted CI
  runners are virtual machines and usually do not. Bare-metal or self-hosted
  only. Counts vary a little more than under Valgrind because of interrupts and
  threads, typically under 1%.
- macOS: Instruments and `kpc` give cycles and instructions on Apple Silicon,
  but the API is private, needs root, and the counts include the scheduler
  noise of P and E cores. Not stable enough to be a hard gate, and not
  reproducible on a hosted runner.

Useful as a secondary signal, not the gate.

### E. Wall time on a controlled runner

Keep the timed bench, but run it on a dedicated, otherwise idle machine.

- Pro: measures what users feel, including I/O.
- Con: needs hardware someone owns and keeps idle, and still varies a few
  percent. This is the cost the project is trying to leave. It stays as the
  secondary, informational number.

## Decision

Primary gate: instruction counts, from option B, taken on Linux. Counted work
(A) stays as the scaling-shape gate. Wall time (E) stays published and
informational, as today. Hardware counters (D) are not required.

Reasons:

- It is the only option that is deterministic, broad and attributable without
  owning a quiet machine, which is the stated problem.
- The macOS limit is a real cost, not a detail. The decision accepts a Linux
  x86_64 baseline as the gate number and does not pretend it predicts the Mac
  absolute number. A gate compares the same scenario on the same platform
  release to release, so the ratio is what matters and it transfers well to
  the question "did this change add work".
- A Linux-only gate also does not hide a macOS-only regression. That class
  (a `kqueue` watcher, `footprint`, APFS behavior) stays with the timed bench
  and the idle and memory checks, which already exist.

Between B and C: prefer gitterrace's own thin runner over callgrind on the
shipped release binary for the gate, because the number then describes the
artifact that ships and the repository adds no new crate dependency.
Revisit iai-callgrind if the runner grows its own baseline, limit and
diff logic beyond a few hundred lines, since that is the code the crate
already maintains.

## Scenarios

A scenario is a fixed command over a pinned fixture, single threaded, small
enough for a 20 to 50 times slowdown:

- the index build of a small pinned repository, with one worker,
- `export` of the same repository,
- one rendering of each page family through the CLI or a library entry
  point: tree, blob, blame, log, diff, search, each stats page,
- the cold insights table builds over that repository.

The corpus pin in `tests/bench/corpus.toml` is reused, so the instruction
count and the timed bench describe the same history. Only the small class
runs under Valgrind. Scaling to huge repositories stays with counted work and
the timed bench.

Thread-dependent paths are measured with the worker count forced to one.
A scenario whose count varies by more than 0.5% between two runs of the same
binary is a defect in the scenario, and the runner fails on it rather than
widening a budget.

## Budget and verdict

- Each scenario stores its instruction total and its top functions in a
  baseline file in `schwarzwald/config/`, next to `work-baseline.json`, written
  only by an explicit baseline command, never by the gate.
- The gate fails red when a scenario grows more than a budget over the
  baseline (start at 2%, since a deterministic count needs far less headroom
  than a clock; the budget is a config value with a reason per scenario that
  deviates). A drop beyond the same budget also fails with a message to
  re-baseline, so that a gain is recorded and not silently spent later.
- The red names the scenario, the old and new totals, and the five functions
  whose inclusive count grew most, from callgrind output.
- Instruction counts depend on the compiler and the libc. The baseline records
  the Rust toolchain version and the libc of the runner image. A change of
  either re-baselines in its own commit with the shift shown, so a toolchain
  bump is never mistaken for a code regression. The runner image and toolchain
  are pinned for this job.

## Where it runs

The release candidate gate runs on a Mac, and Valgrind does not run there. The
choices:

1. A hosted Linux runner job in `ci.yml`, run for the candidate sha as the gate
   already does for `@ci`. No new hardware. A hosted runner is a shared VM, but
   instruction counts do not care about neighbours, which is the point.
   Cost: building a release binary and running small scenarios under callgrind
   is minutes, comparable to an existing job. Valgrind is installed from the
   distribution package, and its version is pinned by the image.
2. A Linux container on the Mac (Docker). Works offline, but a container on
   Apple Silicon is arm64 Linux (Valgrind runs there, but then the baseline is
   aarch64, a second baseline) or emulated x86_64 (slow, and emulation is not
   a faithful instruction stream). The bench already refuses to run while
   Docker is up. Not recommended for the gate.

Recommended: option 1, one hosted job, one baseline (Linux x86_64). The job
uploads the callgrind summaries as an artifact, and the release gate waits for
it exactly as it waits for `@ci`.

## What a release publishes

Per release, from that job: the instruction total per scenario, its change
against the previous release, and the top movers, written to a results file
kept with the release and rendered into `docs/benchmarks.md` by the existing
generated-block mechanism. The timed bench results stay beside it, marked as
wall time on the machine named in the file. The published page says which
number gates and which informs.

## Failure modes this design must survive

- A scenario that does too little: it passes while real work regresses.
  Mitigation: scenarios are chosen from the pages and indexing paths users
  wait on, and a coverage listing of scenarios against the endpoint registry
  fails when a registered page has no scenario or a documented exemption.
- Noise from address-space randomisation or hash seeds: the runner fixes the
  environment (no ASLR in the tool, fixed hasher seeds where the code allows),
  and the stability check above catches the rest.
- Budget creep: budgets and exemptions only fall, in the ratchet file, like the
  other allowlists.

## Red first, class guard

- Red before green: a test commit that adds a deliberate extra loop to one
  scenario's path must turn the gate red, and removing it must turn it green.
  Recorded once when the gate lands.
- Class guard: the coverage listing above (every registered page and the index
  and export paths have a scenario), plus the stability check, plus the
  self-test of the verdict logic on fake callgrind output, which needs no
  Valgrind and runs in `make lint` like the other bench self-tests.

## Open questions for the owner

- Accept a Linux x86_64 number as the gate even though the release is cut on a
  Mac? (Recommended: yes, with the ratio argument above.)
- Is the 2% starting budget right, or should it be set after a first
  baseline shows the real run-to-run spread? (Recommended: measure the spread
  first, then set the budget just above it.)
