#!/usr/bin/env bash
# make browser-linux [REV=main]: the hosted browser job (ci.yml's `browser`) in the Linux
# Playwright container, on a clean clone of one commit, so a Linux-only red (font metrics, the
# classic scrollbar, engine timing) shows before a push instead of 50 minutes after it.
# Release build, `cargo xtask site`, `make browser-deps`, then `make browser-check`, all inside
# deploy/test/browser.Dockerfile. Cargo's registry and target/ live in the named volumes
# gitterrace-cargo-home and gitterrace-target, so a repeat run is
# incremental and the host's target/ is untouched.
# On pass writes .git/browser-pass/<sha>, which act-check.sh runs this for and then requires.
# BROWSER_LINUX_CHECKS=a,b narrows the run to those cases for debugging: it never writes a record.
# Needs docker; refuses when the host load is 24 or more, and takes the machine-wide heavy-run
# lock (vendor/schwarzwald/kit/tools/quiet.sh) so one heavy run goes at a time.
# Usage: browser-linux-run.sh [rev] | --self-test
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
dockerfile=$root/deploy/test/browser.Dockerfile

die() {
  echo "browser-linux: $*" >&2
  exit 1
}

pin() { sed -n 's/.*"playwright-core": *"\([0-9][^"]*\)".*/\1/p' "$root/package.json"; }

# The image tag follows the exact playwright-core pin, and the toolchain the repo's pin.
pins_agree() {
  local want got
  want=$(pin)
  got=$(sed -n 's/^ARG PLAYWRIGHT_TAG=v\(.*\)/\1/p' "$dockerfile")
  [ -n "$want" ] && [ "$want" = "$got" ] ||
    die "browser.Dockerfile PLAYWRIGHT_TAG '$got' is not the playwright-core pin '$want'"
  want=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' "$root/rust-toolchain.toml")
  got=$(sed -n 's/^ARG RUST_TOOLCHAIN=\(.*\)/\1/p' "$dockerfile" | head -1)
  [ -n "$want" ] && [ "$want" = "$got" ] ||
    die "browser.Dockerfile pins Rust '$got', rust-toolchain.toml '$want'"
}

if [ "${1:-}" = --self-test ]; then
  pins_agree
  echo "browser-linux self-test: ok (playwright $(pin))"
  exit 0
fi

if [ "${1:-}" = -h ] || [ "${1:-}" = --help ]; then
  sed -n '2,/^# Usage/p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
fi

rev=${1:-main}
# Re-run under the lock once, waiting up to 10 minutes for it.
if [ -z "${BROWSER_LINUX_LOCKED:-}" ]; then
  BROWSER_LINUX_LOCKED=1 exec bash "$root/vendor/schwarzwald/kit/tools/quiet.sh" --max-load 24 \
    --timeout 600 -- bash "$0" "$@"
fi
command -v docker >/dev/null || die "docker is not installed"
docker info >/dev/null 2>&1 || die "docker is not running"
pins_agree
load=$(uptime | sed 's/.*load averages*: *//' | awk '{gsub(",", ".", $1); print int($1)}')
[ "$load" -lt 24 ] || die "host load $load is 24 or more, try again later"
sha=$(git -C "$root" rev-parse --verify --quiet "$rev^{commit}") || die "no commit $rev"
tmp=$(mktemp -d) || die "no temp dir"
trap 'rm -rf "$tmp"' EXIT
# --no-local: a local clone hardlinks the loose objects, and a hardlinked file read through
# Docker's file sharing fails now and then (gix: "Could not read loose object"). A clone
# over the git protocol writes its own pack.
git clone -q --no-local --no-checkout "$root" "$tmp/r" || die "cannot clone"
git -C "$tmp/r" checkout -q "$sha" || die "cannot check out $sha"
echo "browser-linux: browser checks on ${sha:0:12} in the Linux Playwright container"
tag=v$(pin)
docker build -q -t "gitterrace-browser:$tag" --build-arg "PLAYWRIGHT_TAG=$tag" \
  -f "$dockerfile" "$root/deploy/test" >/dev/null || die "cannot build the browser image"
cpus=$(($(sysctl -n hw.ncpu 2>/dev/null || nproc) / 2))
[ "$cpus" -ge 2 ] || cpus=2
common=$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)
mkdir -p "$common/act-logs" || die "no log dir"
log="$common/act-logs/${sha:0:12}-browser.log"
checks=${BROWSER_LINUX_CHECKS:-}
# The same steps as the hosted job. --init and --ipc=host as Playwright documents for chromium.
# target/ is a named volume (binary and site both land there, as in the hosted job).
if ! docker run --rm --init --ipc=host --cpus "$cpus" --memory 8g \
  -v "$tmp/r:/src" -v gitterrace-cargo-home:/cargo -v gitterrace-target:/src/target -w /src \
  -e CARGO_HOME=/cargo -e "CHECKS=$checks" \
  "gitterrace-browser:$tag" bash -euo pipefail -c '
    cargo build --release --locked -p gitterrace --features test-signin-stderr
    cargo xtask site
    make browser-deps
    if [ -n "$CHECKS" ]; then
      node scripts/verify/browser/browser-check.mjs --bin target/release/git-terrace \
        --checks "$CHECKS"
    else
      make -k browser-check BIN=target/release/git-terrace
    fi' 2>&1 | tee "$log"; then
  sed 's/\x1b\[[0-9;]*m//g' "$log" | grep -E -m 12 'FAIL|error|\*\*\*' >&2
  die "browser checks failed on ${sha:0:12} in Linux, full log $log"
fi
[ -z "$checks" ] || die "narrowed run (BROWSER_LINUX_CHECKS) passed, no pass record written"
mkdir -p "$common/browser-pass" || die "no pass dir"
date -u +%FT%TZ >"$common/browser-pass/$sha" || die "cannot write the pass record"
echo "browser-linux: pass, recorded $common/browser-pass/$sha"
