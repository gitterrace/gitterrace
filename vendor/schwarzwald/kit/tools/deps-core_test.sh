#!/usr/bin/env bash
# tools/deps-core.sh: the toolchain channel comes from rust-toolchain.toml and a floating one
# fails, a need with a quoted test survives a rescan, --check names each gap and exits 1, and a
# rescan after an install still fails on a tool that is not there.
#
#   bash tools/deps-core_test.sh
set -uo pipefail
CORE="$(cd "$(dirname "$0")" && pwd)/deps-core.sh"
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
fails=0
bad() {
    echo "FAIL $1"
    fails=$((fails + 1))
}
# Each case runs in its own shell: the core keeps state in globals.
run() { (cd "$d" && bash -c ". '$CORE'; $1" 2>&1); }

printf '[toolchain]\nchannel = "1.98.0" # pinned\n' >"$d/rust-toolchain.toml"
[ "$(run deps_channel)" = 1.98.0 ] || bad "channel read: $(run deps_channel)"
printf '[other]\nchannel = "9.9.9"\n[toolchain]\nchannel = "1.100.0"\n' >"$d/rust-toolchain.toml"
[ "$(run deps_channel)" = 1.100.0 ] || bad "a channel in another table is not read: $(run deps_channel)"
printf '[toolchain]\nchannel = "stable"\n' >"$d/rust-toolchain.toml"
out=$(run deps_channel) && bad "floating stable passed: $out"
[[ "$out" == *"pins no exact channel"* ]] || bad "floating stable names no reason: $out"
rm "$d/rust-toolchain.toml"
out=$(run deps_channel) && bad "missing file passed: $out"
run deps_toolchain_ok >/dev/null && bad "toolchain_ok passed with no toolchain file"

out=$(run 'deps_need git have git; deps_need "the shell" true; deps_report check') && [[ "$out" == *"everything is installed"* ]] || bad "all present did not pass: $out"

out=$(run 'deps_need absent have no-such-tool-zz; deps_need "python3 3.0+" python3 -c "import sys; sys.exit(sys.version_info < (3, 0))"; deps_report check')
rc=$?
[ "$rc" = 1 ] || bad "a gap did not exit 1 (rc $rc)"
[[ "$out" == *"  absent"* ]] || bad "the gap is not named: $out"
[[ "$out" == *"python3 3.0+"* ]] && bad "a quoted test that holds was reported missing: $out"

out=$(run 'deps_need "python3 3.0+" python3 -c "import sys; sys.exit(sys.version_info < (3, 0))"; deps_rescan; deps_report after') || bad "a quoted test failed on rescan: $out"

out=$(run 'deps_need absent have no-such-tool-zz; DEPS_MISSING=(); deps_rescan; deps_report after')
rc=$?
[ "$rc" = 1 ] && [[ "$out" == *"still missing after install"* ]] || bad "rescan missed a tool still absent (rc $rc): $out"

# Missing at the check, installed before the rescan: the rescan forgets the old gap.
mkdir -p "$d/bin"
out=$(run "deps_need late have late-tool-zz; printf '#!/bin/sh\n' >'$d/bin/late-tool-zz'; chmod +x '$d/bin/late-tool-zz'; PATH='$d/bin':\$PATH; deps_rescan; deps_report after") || bad "rescan kept a gap that was installed: $out"

# deps_pin reads the pin table: the kit rows, a product's own rows after them, an unknown tool fails.
# gitleaks is pinned in mise.toml (the one pin home for mise tools), not in the table. The test
# names its own fixture through SCHWARZWALD_MISE_TOML: a tools copy has no mise.toml beside it.
printf '[tools]\ngitleaks = "8.30.1"\n' >"$d/mise.toml"
want=8.30.1
out=$(SCHWARZWALD_MISE_TOML="$d/mise.toml" run 'deps_pin gitleaks')
[ "$out" = "$want" ] || bad "deps_pin gitleaks: $out want $want"
printf 'xcodegen required xcodegen 2.45.3 project files\n' >"$d/product.table"
out=$(SCHWARZWALD_MISE_TOML="$d/mise.toml" run "deps_pin xcodegen '$d/product.table'")
[ "$out" = 2.45.3 ] || bad "deps_pin of a product row: $out"
run 'deps_pin no-such-tool-zz' >/dev/null && bad "deps_pin passed for an unknown tool"

[ "$fails" = 0 ] && echo "deps-core_test: ok" || echo "deps-core_test: $fails failed"
exit $((fails > 0))
