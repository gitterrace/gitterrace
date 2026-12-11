# Excerpt of a real product Makefile: its own lock, its own exit-code collector, no kit fragments.
BINARY  := acme
# The package that builds the static `acme` binary and, for the apps only, libacme.
CLI_CRATE := acme
# Gates and install use every feature (schwarzwald/config/features.toml); `make build` uses the shipping
# set, which is the crate default (no preview gate). Those are the only two shapes.
FEATURES := --all-features
BUILD_FEATURES ?=

require_tool = command -v $(1) >/dev/null 2>&1 || { echo "error: $(1) not installed. Run: brew install $(2)"; exit 1; }

# Every compiling target runs under this lock (re-entrant), so concurrent sessions queue instead of racing.
LOCKFILE := .build.lock
# The shared schwarzwald checks need tomllib (python 3.11+); the macOS system python3 is 3.9.
SHARED_PY := $(shell /usr/bin/python3 scripts/lib/py311.py)
LOCK     := scripts/dev/build-lock.sh


.PHONY: apple-app-macOS apple-app-iOS apple-app-iOS-device run release-preflight release-gate publisher-key-dry-run dl-worker-deploy dl-worker-verify release build _build install _install fmt lint-conventions lint-shell lint-cross selftest audit-view-handle-cost lint rust-check test-affected test test-primed test-scenarios doc generate check-generated check _check check-portability verify-windows verify-cli _clippy_single _clippy_default _test _doc _deny gate-merged _gate-merged check-full _check-full _test-full setup deps bootstrap ci-package-cli ci-package-app ci-local server lan-up lan-ca test-up test-down test-integration test-e2e e2e-app-update e2e-plugins apple-setup apple-build _apple-build apple-bindings _apple-bindings apple-xcframework-cached apple-xcframework _apple-xcframework apple-xcode apple-check-extensions apple-app-macos _apple-app-macos apple-instrumented _apple-instrumented apple-app-ios _apple-app-ios apple-test-ios apple-uitest-ios doc-shots apple-uitest-ios-case _apple-uitest-ios-case _apple-uitest-ios apple-uitest-ios-recovery _apple-uitest-ios-recovery apple-uitest-ios-motion _apple-uitest-ios-motion apple-uitest-macos _apple-uitest-macos apple-uitest-mac-case _apple-uitest-mac-case apple-uitest-build _apple-uitest-build apple-smoke-ios apple-app-ios-device _apple-app-ios-device apple-smoke apple-link-window-count apple-run apple _apple apple-release _apple-release apple-swift apple-check-ios apple-check apple-warnings apple-periphery _apple-periphery rust-test-only-pub apple-check-package apple-check-xcode-targets apple-test apple-xcframework-check apple-ffi-checksum-parity fmt-swift lint-swift doctor plugins gate-manual

##@ Setup

## setup: Install git hooks and exclude target/ from Spotlight (once per clone)
setup:
	rc=0; \
	git config core.hooksPath scripts/hooks || rc=$$?; \
	touch target/.metadata_never_index apple/.build/.metadata_never_index 2>/dev/null || true; \
	exit $$rc

## deps: Install the toolchain and every tool the gate runs (DEPS=rust|apple|all, CHECK=1 only lists what is missing)
deps:
	@$(if $(CHECK),,$(LOCK) )scripts/dev/deps-run.sh $(or $(DEPS),$(BOOTSTRAP),rust) $(if $(CHECK),--check)

# The earlier name, kept for one release.
bootstrap: deps

##@ Build and run

## run: Open your installed acme Mac app (same as apple-run)
run: apple-run

# The earlier mixed-case names, kept for one release.
apple-app-macOS: apple-app-macos
apple-app-iOS: apple-app-ios
apple-app-iOS-device: apple-app-ios-device

## build: Release build of the CLI with shipping features (BUILD_FEATURES=... to add)
build:
	@$(LOCK) $(MAKE) --no-print-directory _build
_build:
	cargo build --release --package $(CLI_CRATE) $(BUILD_FEATURES)

## install: cargo install the static CLI with the shipping features into ~/.cargo/bin (BUILD_FEATURES=... to add)
install:
	@$(LOCK) $(MAKE) --no-print-directory _install
_install:
	@cargo install --locked --force --path crates/$(CLI_CRATE) $(BUILD_FEATURES) || { \
		rc=$$?; \
		exit $$rc; \
	}
	@# --force: cargo refuses a bin another package (acme-cli) recorded in ~/.cargo/.crates.toml.
	@# The static CLI loads no libacme, so a copy left beside it is dead weight.
	@rm -f "$${CARGO_HOME:-$$HOME/.cargo}/bin/libacme.dylib" "$${CARGO_HOME:-$$HOME/.cargo}/bin/libacme.so"
	@scripts/dev/sign-installed-cli.sh "$${CARGO_HOME:-$$HOME/.cargo}/bin/acme"
	@$(MAKE) --no-print-directory mcp-reload

## plugin-catalogue: Verify the sibling plugins catalogue (signatures, digests, imports) against this build (PLUGINS=dir)
plugin-catalogue:
	@dir="$(if $(PLUGINS),$(PLUGINS),../plugins)"; \
	if [ ! -f "$$dir/plugins.json" ]; then \
		echo "SKIP [plugin-catalogue] no catalogue at $$dir: the plugins repo is not checked out, so it was NOT verified"; \
		exit 0; \
	fi; \
	$(LOCK) cargo run --quiet -p acme --features wasm -- plugin dev-index "$$dir" --check

##@ Check and test
