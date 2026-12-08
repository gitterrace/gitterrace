#!/usr/bin/env bash
# configs/actions/rust-toolchain/pin.sh: the channel, components and targets a toolchain file
# pins reach the action's outputs, extras append, and a floating or missing channel fails.
#
#   bash configs/actions/rust-toolchain/pin_test.sh
set -uo pipefail
PIN="$(cd "$(dirname "$0")" && pwd)/pin.sh"
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
fails=0
expect() { # name, want-rc, want-output, file body, [extra components], [extra targets], [x: whole line]
    printf '%s' "$4" >"$d/rust-toolchain.toml"
    out=$(EXTRA_COMPONENTS="${5:-}" EXTRA_TARGETS="${6:-}" bash "$PIN" "$d/rust-toolchain.toml" 2>&1)
    rc=$?
    if [ "$rc" != "$2" ] || ! grep -q"${7:-}" -F -- "$3" <<<"$out"; then
        echo "FAIL $1: rc $rc (want $2), output: $out"
        fails=$((fails + 1))
    fi
}
full='# a comment
[toolchain]
channel = "1.98.0" # pinned
components = ["clippy", "rustfmt"]
targets = ["aarch64-apple-darwin", "x86_64-apple-darwin"]
'
expect "channel read" 0 "channel=1.98.0" "$full"
expect "components read" 0 "components=clippy,rustfmt" "$full"
expect "targets read" 0 "targets=aarch64-apple-darwin,x86_64-apple-darwin" "$full"
expect "extra components append" 0 "components=clippy,rustfmt,llvm-tools" "$full" "llvm-tools"
expect "extra targets append, spaces dropped" 0 "targets=aarch64-apple-darwin,x86_64-apple-darwin,aarch64-unknown-linux-gnu,x86_64-unknown-linux-gnu" "$full" "" "aarch64-unknown-linux-gnu, x86_64-unknown-linux-gnu"
expect "no components line gives the extras alone" 0 "components=rustfmt" $'[toolchain]\nchannel = "1.100.0"\n' "rustfmt"
expect "a key in another table is not read" 0 "targets=" $'[other]\ntargets = ["x"]\n[toolchain]\nchannel = "1.98.0"\n' "" "" x
expect "floating stable fails" 1 "pins no exact channel" $'[toolchain]\nchannel = "stable"\n'
expect "no channel fails" 1 "pins no exact channel" $'[toolchain]\ncomponents = ["clippy"]\n'
out=$(bash "$PIN" "$d/missing.toml" 2>&1) && {
    echo "FAIL missing file: rc 0, output: $out"
    fails=$((fails + 1))
}
[ "$fails" = 0 ] && echo "pin_test: ok" || echo "pin_test: $fails failed"
exit $((fails > 0))
