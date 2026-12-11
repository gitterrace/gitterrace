# The rust area: cargo steps.
.PHONY: rust-fmt rust-test _rust-warm

##@ Rust
## rust-fmt: Format check, FIX=1 rewrites
rust-fmt:
	cargo fmt $(call flag,FIX,,-- --check)

## rust-test: The cargo tests
rust-test: _rust-warm
	cargo test --workspace --no-fail-fast

_rust-warm:
	cargo fetch --locked

CHECK_STEPS += rust-fmt
TEST_STEPS += rust-test
