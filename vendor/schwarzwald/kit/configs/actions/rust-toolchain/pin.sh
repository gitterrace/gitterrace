#!/usr/bin/env bash
# Print channel=, components= and targets= for GITHUB_OUTPUT from a rust-toolchain.toml, with
# EXTRA_COMPONENTS and EXTRA_TARGETS (comma separated) appended. Exit 1 when the file has no
# exact channel: a floating `stable` is the drift the pin exists to stop.
#
#   pin.sh rust-toolchain.toml
set -euo pipefail
f=${1:?usage: pin.sh rust-toolchain.toml}
[ -f "$f" ] || {
    echo "pin.sh: $f not found" >&2
    exit 1
}

# The value of `key = ...` under [toolchain]: a quoted string, or a one-line array of them, as
# a comma-separated list. Comments and other tables are skipped.
value() {
    awk -v key="$1" '
        /^[[:space:]]*\[/ { in_tc = ($0 ~ /^[[:space:]]*\[toolchain\][[:space:]]*(#.*)?$/); next }
        in_tc {
            line = $0
            sub(/[[:space:]]*#.*/, "", line)
            if (line !~ "^[[:space:]]*" key "[[:space:]]*=") next
            sub(/^[^=]*=[[:space:]]*/, "", line)
            gsub(/[][" \t]/, "", line)
            print line
            exit
        }
    ' "$f"
}

join() {
    local a=$1 b=$2
    b=${b// /}
    if [ -n "$a" ] && [ -n "$b" ]; then echo "$a,$b"; else echo "$a$b"; fi
}

channel=$(value channel)
case "$channel" in
    "" | stable | beta | nightly)
        echo "pin.sh: $f pins no exact channel (got '${channel}'). Name a version like 1.98.0" >&2
        exit 1
        ;;
esac
echo "channel=$channel"
echo "components=$(join "$(value components)" "${EXTRA_COMPONENTS:-}")"
echo "targets=$(join "$(value targets)" "${EXTRA_TARGETS:-}")"
