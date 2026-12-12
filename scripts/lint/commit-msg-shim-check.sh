#!/usr/bin/env bash
# The tracked commit-msg shim reaches the kit hook in this repository: a bad subject is refused and
# a good one passes. The kit's own test runs the hook in a sandbox, which a shim cannot do (it finds
# the kit through the repository it runs in), so this runs the shim where it lives.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
msg=$(mktemp)
trap 'rm -f "${msg}"' EXIT
printf 'Added the thing.\n' >"${msg}"
if bash scripts/hooks/commit-msg "${msg}" >/dev/null 2>&1; then
  echo "commit-msg-shim: a subject not in type(scope): form was let through" >&2
  exit 1
fi
printf 'fix(hooks): keep the shim wired\n' >"${msg}"
bash scripts/hooks/commit-msg "${msg}" >/dev/null
echo "commit-msg-shim: ok"
