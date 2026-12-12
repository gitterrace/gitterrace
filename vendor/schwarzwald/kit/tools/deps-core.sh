#!/usr/bin/env bash
# The shared core of a product's `make deps` installer. Source it, then list what the product
# needs and report:
#
#   . vendor/schwarzwald/kit/tools/deps-core.sh
#   deps_need "rust $(deps_channel) (rust-toolchain.toml)" deps_toolchain_ok
#   deps_need shellcheck have shellcheck
#   deps_report check || exit $?        # --check: print what is missing, exit 1 if anything is
#   ...install what is missing (the product's own brew/apt/cargo lines)...
#   deps_rescan && deps_report after    # the same list again, after the install
#
# The product keeps its tool list, versions and install commands. This file owns the contract
# every installer shares: the toolchain comes from rust-toolchain.toml (never a second copy of
# the version), a need is a label plus a test command, and a check that finds a gap names each
# one and exits 1, so CI and a fresh laptop fail the same way. Nothing here installs anything
# or pipes a remote installer into a shell.

DEPS_MISSING=()
DEPS_NEEDS=()

have() { command -v "$1" >/dev/null 2>&1; }
note() { printf 'deps: %s\n' "$*"; }

# The exact channel rust-toolchain.toml pins, from the [toolchain] table. Exits 1, naming the
# file, when it pins none: a floating `stable` would install a toolchain the gate never used.
deps_channel() {
    local f=${1:-rust-toolchain.toml} c
    [ -f "$f" ] || {
        note "$f not found" >&2
        return 1
    }
    c=$(awk '
        /^[[:space:]]*\[/ { in_tc = ($0 ~ /^[[:space:]]*\[toolchain\][[:space:]]*(#.*)?$/); next }
        in_tc && /^[[:space:]]*channel[[:space:]]*=/ {
            sub(/[[:space:]]*#.*/, ""); sub(/^[^=]*=[[:space:]]*/, ""); gsub(/["[:space:]]/, ""); print; exit
        }' "$f")
    case "$c" in
    "" | stable | beta | nightly)
        note "$f pins no exact channel (got '$c'). Name a version like 1.98.0" >&2
        return 1
        ;;
    esac
    printf '%s\n' "$c"
}

# deps_pin <tool> [table...]: the version the pin table pins for <tool>, or - for none. The table
# is doctor-tools.table next to this file, plus any product table named after it, so an installer
# reads the same pin doctor.sh and the CI install step read. Exits 1 when the tool is not listed.
deps_pin() {
    local tool=$1 here
    shift
    here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
    local args=() t
    for t in "$@"; do args+=(--extra "$t"); done
    python3 "$here/pin-table.py" ${args[@]+"${args[@]}"} get "$tool"
}

# Is the pinned toolchain installed? rustup run fails when it is not, without installing it.
deps_toolchain_ok() {
    local c
    c=$(deps_channel "$@") || return 1
    have rustup && rustup run "$c" cargo --version >/dev/null 2>&1
}

# deps_need <label> <test command...>: record <label> as missing when the test fails. The
# need is remembered, so deps_rescan can ask the same list again after an install.
deps_need() {
    local label=$1
    shift
    DEPS_NEEDS+=("$label"$'\t'"$(printf '%q ' "$@")")
    "$@" >/dev/null 2>&1 || DEPS_MISSING+=("$label")
}

# Ask every recorded need again, from scratch.
deps_rescan() {
    local entry label cmd
    DEPS_MISSING=()
    for entry in "${DEPS_NEEDS[@]+"${DEPS_NEEDS[@]}"}"; do
        label=${entry%%$'\t'*}
        cmd=${entry#*$'\t'}
        # The test command was recorded with printf %q, so eval gives back the same words.
        eval "$cmd" >/dev/null 2>&1 || DEPS_MISSING+=("$label")
    done
}

# deps_report check|after. Returns 0 when nothing is missing. `check` lists the gaps and
# returns 1, for `--check` and for a caller that installs only on a gap. `after` is the same
# list after an install: a tool still missing then is a failed install, never a silent pass.
deps_report() {
    local when=${1:-check}
    if [ "${#DEPS_MISSING[@]}" -eq 0 ]; then
        note "everything is installed"
        return 0
    fi
    if [ "$when" = after ]; then note "still missing after install:"; else note "missing:"; fi
    printf '  %s\n' "${DEPS_MISSING[@]}"
    return 1
}
