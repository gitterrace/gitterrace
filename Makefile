# gitterrace. `make` lists the targets a person runs; the steps `make check` composes are
# commented with `#` and left out of the list. One .PHONY line per section.

.DEFAULT_GOAL := help

# The compiler rust-toolchain.toml pins. `cargo install` warns when that file picks it
# implicitly, so install names it.
TOOLCHAIN := $(shell sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)
# Where cargo puts its output: CARGO_TARGET_DIR when the shell sets it, else target.
CARGO_OUT := $${CARGO_TARGET_DIR:-target}
RELEASE_BIN := target/release/git-terrace
BENCH_REPOS := --repos control,git,rust
TARGET_PRUNE := vendor/schwarzwald/kit/tools/target-prune.py
# Scratch output of site-shots and app-icon: pruned by age, with the cargo units.
GC_ALSO := --also target/site-shots --also target/app-icon
# The release memory budget, `make test-memory`: about 35 minutes on a 4-core runner.
MEMORY_TEST := cargo test --release --no-fail-fast -p gitterrace-web --test memory_budget

# This make's flags stay here: `make -k check` put `k` in MAKEFLAGS, and the C builds cargo
# runs (jemalloc's) read it as a target and failed. A recipe's own `make` passes its flags.
unexport MAKEFLAGS MFLAGS

##@ Build and run
.PHONY: deps setup build install preview size

## deps: Install Rust and every tool the gate runs, at CI's versions (BROWSERS=1 adds browsers)
deps:
	bash scripts/dev/deps-run.sh $(if $(BROWSERS),--browsers)

## setup: Keep search indexers out of build, bench and agent dirs (once per machine)
setup:
	python3 scripts/bench/indexing-run.py --apply

## build: Release binary
build:
	@python3 scripts/bench/indexing-run.py --apply-dir "$(CARGO_OUT)"
	cargo build --release -p gitterrace

## install: Install git-terrace into ~/.cargo/bin, so git runs it as git terrace
install:
	cargo +$(TOOLCHAIN) install --locked --path crates/gitterrace

## lint-tools: Install the CI-pinned shellcheck and shfmt into .tools/bin, preferred by lint (Linux)
lint-tools:
	bash .github/actions/lint-tools/linux-install.sh .tools/bin

## preview: Rebuild and restart the preview (PREVIEW_ADDR, PREVIEW_REPOS="a b")
preview:
	@bash scripts/dev/preview-run.sh

##@ Check gates
.PHONY: check check-static check-built built-gates built-test fmt clippy clippy-features \
	clippy-cross lint lint-tools harness-links test doc theme actions send-vectors diffs-anchor names \
	lines docs-check gc-guard bench-guard deny

## check: Every gate, in the order CI runs them
check: gc-guard theme actions send-vectors diffs-anchor names lines bench-guard \
	docs-check site-frame fmt clippy clippy-features clippy-cross lint deny test doc

## check-static: The check steps that build nothing, in the same order, fast and cargo-build free
check-static: gc-guard actions send-vectors diffs-anchor names lines fmt lint

## check-built: The check steps check-static leaves out, in order, for a runner that skips them
check-built: built-gates built-test doc

## built-gates: The check-built steps before the tests, so a CI runner can run them apart
built-gates: theme bench-guard docs-check site-frame clippy clippy-features clippy-cross deny

## built-test: The tests, the middle of check-built, so a CI runner can run them apart
built-test: test

# fmt: Check formatting
fmt:
	cargo fmt --all -- --check

# clippy: Clippy, warnings are errors. Tests marked cfg(not(debug_assertions)) compile only in
# release, so every such test target is linted there too: found by its marker, never by name.
clippy:
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy --release $$(grep -l 'cfg(not(debug_assertions))' crates/*/tests/*.rs \
		| sed -E 's#crates/([^/]+)/tests/(.+)\.rs#-p \1 --test \2#') -- -D warnings

# clippy-features: Clippy on each crate that has features, built without them. The workspace run
# above unifies features (dev-dependencies turn them on), so a lint that only fires in the shipped
# build, such as an item used only under a feature, would never run.
clippy-features:
	cargo clippy -p gitterrace-index -p gitterrace-types --lib --no-default-features -- -D warnings

# clippy-cross: Clippy on every target, tests included, for each target under [cross] in
# lint.toml (or CROSS="a b"; CROSS=none skips): Windows natively, Linux in Docker. Code behind a
# cfg the host never builds fails here, not on a weekly runner. A target that cannot run (no
# rustup target, no Docker) fails in CI and is skipped with a note elsewhere.
clippy-cross:
	@if [ "$(CROSS)" = none ]; then echo "clippy-cross: CROSS=none, skipped"; exit 0; fi; \
	bash vendor/schwarzwald/kit/tools/cross-clippy.sh $(CROSS); rc=$$?; \
	if [ $$rc -eq 2 ] && [ -z "$$CI" ]; then echo "clippy-cross: a target could not run, skipped"; \
	else exit $$rc; fi

## lint: External linters (typos, vale, shellcheck, ruff, pyright, ast-grep, ...)
lint: harness-links
	python3 scripts/lint/tools-check.py --self-test
	python3 scripts/lint/tools-check.py --run
	python3 scripts/verify/ci-budget-check.py --self-test
	python3 scripts/dev/cache-run.py --self-test

## deny: cargo deny, as CI's job runs it: a new advisory against a locked crate is red here
## first, not on a tag. Skipped with a note where cargo-deny is not installed.
deny:
	@if ! command -v cargo-deny >/dev/null 2>&1; then \
		echo "deny: cargo-deny not installed, skipped (cargo install cargo-deny --locked)"; \
		exit 0; \
	fi; \
	cargo deny --locked check

# harness-links: The shared skills and agents are linked and harness.env names every key.
# Scoped to this checkout and this clone (a .wt clone checks its main checkout's links): another
# repository's stale clone does not turn this lint red, `make hygiene` is the machine-wide check.
# Skipped, with a line saying so, on a clone without the shared kit checkout.
harness-links:
	@set -e; h="$${HARNESS_KIT:-$(CURDIR)/../../tendir/schwarzwald}/internal/harness/tools"; \
	if [ ! -d "$$h" ]; then \
		echo "harness-links: skipped, no shared kit checkout (set HARNESS_KIT)"; exit 0; \
	fi; \
	top=$$(git rev-parse --show-toplevel); repo=$$top; \
	case "$$(basename "$$(dirname "$$top")")" in .wt) repo=$$(dirname "$$(dirname "$$top")");; esac; \
	python3 "$$h/harness-env-check.py" schwarzwald/config/harness.env; \
	python3 "$$h/harness-link.py" --check --repo "$$repo" --clone "$$top" || \
		{ echo "links missing: run python3 $$h/harness-link.py" >&2; exit 1; }

## hygiene: The machine-wide harness check, every checkout and every .wt clone (no gate calls it)
hygiene:
	@set -e; h="$${HARNESS_KIT:-$(CURDIR)/../../tendir/schwarzwald}/internal/harness/tools"; \
	if [ ! -d "$$h" ]; then \
		echo "hygiene: no shared kit checkout (set HARNESS_KIT)" >&2; exit 1; \
	fi; \
	python3 "$$h/harness-link.py" --check || \
		{ echo "links missing: run python3 $$h/harness-link.py" >&2; exit 1; }

## test: All tests
# Every suite runs even after one fails, and every test binary within it (--no-fail-fast), so
# one run lists every failure; the target still fails at the end if any did. MEMORY=0 leaves
# the release memory budget out: CI runs it as a job of its own, beside the gate.
test:
	@rc=0; \
	cargo test --workspace --no-fail-fast || rc=1; \
	$(if $(filter 0,$(MEMORY)),,$(MEMORY_TEST) || rc=1;) \
	cargo test --release --no-fail-fast -p gitterrace-index --test latency || rc=1; \
	exit $$rc

# test-memory: The release memory budget alone
test-memory:
	$(MEMORY_TEST)

# doc: Docs, warnings are errors
doc:
	RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace

# theme: Snapshot matches its manifest, generated files match the snapshot
theme:
	python3 vendor/schwarzwald/kit/check.py
	cargo xtask theme

# actions: Example actions work per OS profile (stubbed PATH)
actions:
	sh scripts/lint/actions-check.sh

# send-vectors: Check send.js against the shared send vectors
send-vectors:
	node scripts/verify/send-vectors-check.mjs

# diffs-anchor: Check diffs.js keeps an #fN target pinned through shrink and growth
diffs-anchor:
	node scripts/verify/diffs-anchor-check.mjs

# names: File, env and project names follow the conventions
names:
	python3 scripts/lint/names-check.py --self-test
	python3 scripts/lint/names-check.py

# size: Lines per language at HEAD, the size metric (the languages insight)
size:
	cargo run -q -p gitterrace -- insights languages .

# lines: Source files stay under 600 lines, comments carry no process labels, and a release
# section about to be tagged is exactly what git-cliff makes
lines:
	python3 vendor/schwarzwald/kit/lint/file-length.py --repo .
	python3 scripts/lint/text-check.py --self-test && python3 scripts/lint/text-check.py
	python3 scripts/lint/stubs-check.py --self-test && python3 scripts/lint/stubs-check.py
	python3 scripts/lint/types-check.py --self-test && python3 scripts/lint/types-check.py
	python3 scripts/lint/changelog-check.py --self-test && python3 scripts/lint/changelog-check.py
	python3 scripts/lint/docs-install-check.py --self-test
	python3 scripts/lint/docs-install-check.py
	python3 vendor/schwarzwald/kit/tools/verify-docs.py --check docs/getting-started.md
	python3 scripts/lint/bench-inert-check.py --self-test
	python3 scripts/lint/browser-all-check.py --self-test && python3 scripts/lint/browser-all-check.py
	python3 scripts/lint/lazy-ready-check.py --self-test && python3 scripts/lint/lazy-ready-check.py
	python3 scripts/lint/browser-click-check.py --self-test
	python3 scripts/lint/browser-click-check.py
	python3 scripts/lint/browser-wait-check.py --self-test
	python3 scripts/lint/browser-wait-check.py
	python3 scripts/verify/disk-room-check.py --self-test
	python3 scripts/verify/disk-room-check.py --workflows
	python3 scripts/lint/overlay-one-way-check.py --self-test
	python3 scripts/lint/overlay-one-way-check.py
	python3 scripts/lint/browser-gate-check.py --self-test
	bash scripts/verify/browser-linux-run.sh --self-test
	python3 scripts/lint/browser-gate-check.py
	python3 scripts/lint/net-timeout-check.py --self-test
	python3 scripts/lint/net-timeout-check.py
	python3 scripts/lint/apt-sources-check.py --self-test
	python3 scripts/lint/apt-sources-check.py
	python3 scripts/lint/runner-env-check.py --self-test
	python3 scripts/lint/runner-env-check.py
	python3 scripts/lint/workflow-actions-check.py --self-test
	python3 scripts/lint/workflow-actions-check.py
	python3 scripts/lint/help-inert-check.py --self-test
	python3 scripts/lint/help-inert-check.py

# site-frame: The built site carries the kit's frame (the kit's site-frame lint). The site is
# build output, absent on a fresh clone, so [frame] html in lint.toml names target/site and the
# lint runs here, after cargo xtask site builds it, not in the lint step.
site-frame:
	cargo xtask site
	python3 vendor/schwarzwald/kit/lint/site-frame.py --repo .

# docs-check: Generated files are up to date, and the dev scripts pass their self-tests
docs-check:
	python3 scripts/bench/bench-report.py --check
	bash scripts/land-check.sh --self-test
	python3 scripts/release/site/site-check.py --self-test
	node scripts/release/site/site-render.mjs --self-test
	node scripts/release/demo-export.mjs --self-test
	python3 scripts/lint/commits-check.py --self-test
	python3 scripts/lint/tracked-check.py --self-test
	bash scripts/lib/python-run.sh vendor/schwarzwald/kit/tools/golden.py --self-test
	bash scripts/verify/golden-proof-run.sh --self-test
	bash scripts/dev/linux-run.sh --self-test
	bash scripts/dev/macos-run.sh --self-test
	bash scripts/verify/docker-check.sh --self-test
	cargo xtask check

# gc-guard: Daily silent gc, then the gc self-test on a fixture tree
gc-guard:
	@python3 $(TARGET_PRUNE) --auto $(GC_ALSO)
	@python3 $(TARGET_PRUNE) --self-test

# bench-guard: The bench harness still works, on a tiny generated repo
bench-guard:
	python3 scripts/bench/indexing-run.py --self-test
	cargo build -q -p gitterrace
	python3 scripts/bench/bench-run.py --synthetic --bin $(CARGO_OUT)/debug/git-terrace >/dev/null
	bash scripts/bench/bench-budget-check.sh $(CARGO_OUT)/debug/git-terrace
	python3 scripts/bench/bench-report.py --self-test
	python3 scripts/bench/bench-quiet-lib.py
	python3 scripts/bench/bench-events-lib.py
	python3 scripts/bench/bench-night-lib.py
	python3 scripts/bench/bench-idle-check.py --self-test
	python3 scripts/bench/bench-mem-lib.py
	python3 scripts/bench/bench-scan-lib.py
	python3 scripts/bench/bench-source-lib.py
	python3 scripts/verify/release-identity-check.py --self-test $(CARGO_OUT)/debug/git-terrace
	python3 scripts/bench/speed-check.py --self-test
	python3 scripts/release/bench-match-check.py --self-test
	python3 scripts/bench/bench-ci-run.py --self-test

##@ Counted work
.PHONY: work-check work-baseline work-guard

# The counted-work tests build with the count-work feature of gitterrace: the export's link scan
# and the objects pages read count into process-wide counters (gitterrace-types/src/work.rs).
WORK_TEST := cargo test -p gitterrace --features count-work --bin git-terrace \
	--no-fail-fast work_tests::

## work-check: Counted work against schwarzwald/config/work-baseline.json and its scaling bands
work-check: work-guard
	$(WORK_TEST)

## work-baseline: Rewrite the counted-work baseline (refused while the work scales badly)
work-baseline:
	TEST_WORK_UPDATE=1 $(WORK_TEST)

## work-guard: Fails when a build of the workspace would turn count-work on
work-guard:
	@if cargo tree --workspace --locked -e normal,build,features --prefix none \
		| grep -qE 'count-work|test-signin-stderr'; then \
		echo "a test feature is on in a normal build of the workspace:"; \
		echo "a shipped binary would count work or print sign-in codes"; \
		exit 1; \
	fi

##@ Slow checks, not in check
.PHONY: memory-check speed-check browser-deps browser-check browser-behavior browser-pixel \
	browser-reap browser-disk browser-err docker-check coverage-check act-check browser-linux

## memory-check: An idle server's memory stays flat as history and tree grow (about 5 minutes)
memory-check: build
	python3 scripts/bench/memory-check.py --bin $(RELEASE_BIN)
	TEST_MEMORY_WIDE=100000 cargo test --release --no-fail-fast -p gitterrace-web \
		--test memory_budget idle_memory_is_flat_in_tree_size

## speed-check: Cold first pages on the rust and linux bench clones stay in budget (~10 min)
speed-check: build
	python3 scripts/bench/speed-check.py --bin $(RELEASE_BIN)

# BASE and REV default to HEAD~1 and HEAD. MUTANTS_PKG and MUTANTS_FILES (src globs) add
# cargo-mutants on the files whose tests moved.
## coverage-check: A test-only change keeps covered lines, branch %, caught mutants (hours)
coverage-check:
	python3 scripts/verify/coverage-check.py --self-test
	bash scripts/verify/coverage-run.sh $(or $(BASE),HEAD~1) target/coverage/before
	bash scripts/verify/coverage-run.sh $(or $(REV),HEAD) target/coverage/after
	python3 scripts/verify/coverage-check.py target/coverage/before target/coverage/after

## browser-deps: Install the pinned browser check deps and their Playwright browsers
browser-deps: PWCLI = node_modules/playwright-core/cli.js
browser-deps:
	npm ci --no-audit --no-fund
	PLAYWRIGHT_SKIP_BROWSER_GC=1 node $(PWCLI) install chromium webkit firefox

## browser-check: Real-browser checks of the served pages (BIN=path to git-terrace)
browser-check: browser-reap browser-disk browser-err
	node scripts/verify/browser/browser-check.mjs $(if $(BIN),--bin $(BIN))

## browser-behavior: The behavior tier only, every engine (BIN=path to git-terrace)
browser-behavior: browser-reap browser-disk browser-err
	node scripts/verify/browser/browser-check.mjs --tier behavior $(if $(BIN),--bin $(BIN))

## browser-pixel: The pixel tier only, every engine, marked as the reference run
browser-pixel:
	node scripts/verify/browser/browser-check.mjs --tier pixel --pixel-ref $(if $(BIN),--bin $(BIN))

## browser-reap: A killed or throwing browser check leaves no test server behind
browser-reap:
	node scripts/verify/browser/reap-check.mjs $(if $(BIN),--bin $(BIN))

## browser-disk: --from-disk shows a disk edit to a stylesheet and a script in the served page
browser-disk:
	node scripts/verify/browser/disk-check.mjs $(if $(BIN),--bin $(BIN))

## browser-err: A same-origin 4xx or 5xx fails a browser case unless the case expects it
browser-err:
	node scripts/verify/browser/err-check.mjs $(if $(BIN),--bin $(BIN))

## docker-check: Build the Docker image and serve a mounted repository with it (needs docker)
docker-check:
	bash scripts/verify/docker-check.sh

## browser-linux: The hosted browser job in the Linux Playwright container on REV, needs docker
browser-linux:
	bash scripts/verify/browser-linux-run.sh $(or $(REV),main)

# scripts/hooks/pre-push refuses to push main at a commit without this pass (or a release-gate one).
## act-check: ci.yml's push jobs through act on a clean clone of REV (default main), needs docker
act-check:
	bash scripts/verify/act-check.sh $(or $(REV),main)

##@ Bench
.PHONY: bench bench-ci bench-report

## bench: Benchmark the pinned corpus (needs the network). LARGE=1 adds linux (about 30 GB)
bench: build
	python3 scripts/bench/bench-idle-check.py
	$(if $(LARGE),BENCH_LARGE=1 )python3 scripts/bench/bench-run.py --bin $(RELEASE_BIN) \
		$(if $(LARGE),--large,$(BENCH_REPOS))
	python3 scripts/bench/bench-report.py

## bench-ci: Bench the binary the tag's release run built (TAG=vX.Y.Z, macOS, tag checked out)
bench-ci:
	python3 scripts/bench/bench-idle-check.py
	python3 scripts/bench/bench-ci-run.py $(or $(TAG),$(error TAG=vX.Y.Z is required)) $(BENCH_REPOS)
	python3 scripts/bench/bench-report.py

## bench-report: Write the newest results into docs/benchmarks.md
bench-report:
	python3 scripts/bench/bench-report.py

##@ Site and release
.PHONY: docs-gen domains changelog reach release-gate release-identity site deploy demo \
	demo-deploy site-preview app-icon site-render site-shots shipped

## docs-gen: Regenerate every generated file (docs, README blocks) and build the site
docs-gen:
	cargo xtask generate

## domains: gitterrace.dev serves and every other host redirects to it
domains:
	python3 scripts/release/site/site-check.py domains

# Regenerates and commits the version's changelog section, tags HEAD, runs both changelog checks,
# the release check's gate on macOS (memory included), the macOS smoke test and ci.yml full on
# the hosted runners for the exact commit, with `make work-check` as the performance gate (the
# timed bench checks run as information only), then pushes main and the tag in one atomic push.
# ACT=1 adds the Ubuntu jobs through act. RETAG=1 re-tags an unpublished release.
# scripts/hooks/pre-push refuses a tag without its pass record or apart from main.
## release-gate: Gate, tag and push a release (VERSION=x.y.z, RETAG=1 to re-tag)
release-gate:
	bash scripts/release/gate-run.sh $(or $(VERSION),$(error VERSION=x.y.z is required))

# The binary a release published is the code its bench measured: the code, constants and
# data of both compared, the link's UUID and the signature left out (a Mach-O is never
# byte-identical across two machines). Run after the release workflow, before the deploy.
# A local build can never match: the runner's artifact is the reference.
## release-identity: Compare the runner's benched build with the published one (TAG=, RELEASED=)
release-identity:
	python3 scripts/verify/release-identity-check.py --ci \
		$(or $(TAG),$(error TAG=vX.Y.Z is required)) \
		$(or $(RELEASED),$(error RELEASED=<published binary or .tar.gz> is required))

# Writes the section from the commits since the last tag, in place of the generated Unreleased
# section. The date is the release's publish day in UTC (the kit's release-date.sh, which
# changelog-gen.sh calls): the tag's tagger date, or RELEASE_AT
# while the gate has not tagged yet. Needs git-cliff 2.14.2.
## changelog: Prepend the release's section to CHANGELOG.md (VERSION=x.y.z)
changelog:
	python3 scripts/release/changelog-run.py
	bash vendor/schwarzwald/kit/tools/changelog-gen.sh \
		$(or $(VERSION),$(error VERSION=x.y.z is required))

# On demand only, never in the gate: downloads, tap clones and traffic through gh, read only.
# Each run adds a snapshot under ~/.local/share/schwarzwald/reach, outside the repository.
## reach: Report adoption (release downloads, tap clones, visitors) with the change since last week
reach:
	bash vendor/schwarzwald/kit/tools/reach-stats.sh .

# site: Refuse to publish install lines before the repository, tap and release tag answer
site: docs-check
	python3 scripts/release/site/site-check.py release

## deploy: Build the site from a clean HEAD into target/site and ship it with wrangler deploy
deploy: shipped site site-render
	@test -s target/site/404.html || \
		{ echo "target/site/404.html missing: not_found_handling has nothing to serve"; exit 1; }
	cargo run -q -p xtask -- deploy-check
	npx wrangler@4 deploy

# demo: the pinned jq and ripgrep (scripts/lib/corpus-lib.mjs, the screenshots' trees) exported in
# public mode, then the export checks. Needs node and the network on the first run.
## demo: Build the live demo (jq and ripgrep, exported) into target/demo
demo: build
	node scripts/release/demo-export.mjs

## demo-deploy: Ship target/demo, rebuilt from a clean HEAD, to demo.gitterrace.dev
demo-deploy: shipped demo
	npx wrangler@4 deploy --config deploy/demo/wrangler.toml

# site-preview serves target/site through the same assets runtime as the deploy, so the
# headers, the redirects and the 404 page behave as on gitterrace.dev. It builds the site from
# the files as they are and writes no tracked file, so it is safe in any checkout. Needs node.
# The touch icon and the link preview come from site-render, which needs the browsers.
## site-preview: Build the website and serve it on http://127.0.0.1:4343 (SITE_PORT)
site-preview:
	cargo xtask site
	npx --yes wrangler@4 dev --ip 127.0.0.1 --port $(or $(SITE_PORT),4343)

# app-icon: Render the macOS icon install-handler gives gitterrace-open.app, from
# docs/brand/mark-dark.svg (macOS, needs browsers)
app-icon:
	node scripts/release/site/icon-render.mjs

# site-render: Render the touch icon from docs/brand, the link preview into target/site, and the
# WebPs from target/site-shots when present (needs cwebp then)
site-render:
	node scripts/release/site/site-render.mjs

# site-shots builds, serves jq and ripgrep pinned in ~/.cache/gitterrace-shots with
# scripts/release/site/site-shots/config, shoots to target/site-shots and docs/screenshots,
# builds the site the render checks its links against, renders the WebPs, then generates.
# Needs browsers (make browser-deps), so not in check.
## site-shots: Retake every screenshot (needs browsers, so not in check)
site-shots: build
	@test -f node_modules/playwright-core/index.mjs || \
		{ echo "site-shots: no browsers, run make browser-deps first" >&2; exit 1; }
	node scripts/release/site/site-shots-run.mjs
	cargo xtask site
	node scripts/release/site/site-render.mjs
	cargo xtask generate

# shipped: The tree is clean, so the site deploy builds is the one HEAD builds
shipped:
	@test -z "$$(git status --porcelain)" || \
		{ echo "uncommitted changes: commit them, a deploy builds HEAD only"; \
		git status --short; exit 1; }

##@ Maintenance
.PHONY: gc

# DRY=1 only reports. BENCH=1 also prunes the cached benchmark clones by age.
## gc: Prune cargo units and scratch output unused for DAYS (default 7, DRY=1, BENCH=1)
gc:
	python3 $(TARGET_PRUNE) --days $(or $(DAYS),7) $(GC_ALSO) \
		$(if $(filter 1,$(BENCH)),--also $(or $(GITTERRACE_BENCH_DIR),$(HOME)/.cache/gitterrace-bench)) \
		$(if $(filter 1,$(DRY)),--dry-run)

include vendor/schwarzwald/kit/configs/help.mk
