#!/usr/bin/env bash
# The tracked commit-msg shim reaches the kit hook in this repository. The kit's own test runs the
# hook in a sandbox, which a shim cannot do (it finds the kit through the repository it runs in), so
# the shim runs here, where it lives, on one good message and the refusals the hook owns: a bad
# subject form, a tracker code, a planning label, a process word.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
msg=$(mktemp)
trap 'rm -f "${msg}"' EXIT
fail=0
# expect <label> <ok|refused> <message>
expect() {
  local got=ok
  printf '%s\n' "$3" >"${msg}"
  bash scripts/hooks/commit-msg "${msg}" >/dev/null 2>&1 || got=refused
  if [[ ${got} != "$2" ]]; then
    echo "commit-msg-shim: $1: want $2, got ${got}" >&2
    fail=1
  fi
}
expect "a plain message passes" ok $'fix(web): count code age\n\nBody text.'
expect "a free-form subject is refused" refused $'Added the thing.\n\nBody text.'
expect "an unknown type is refused" refused $'wip: scrolling\n\nBody text.'
expect "a tracker code is refused" refused $'fix(web): one strip\n\nSee #a1b2c3 for the ruling.'
expect "a planning label is refused" refused $'fix(web): hint\n\nMoves G12.'
expect "a process word is refused" refused $'fix(web): hint\n\nAs the coordinator asked.'
((fail == 0)) || exit 1
echo "commit-msg-shim: ok"
