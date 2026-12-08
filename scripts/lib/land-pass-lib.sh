#!/usr/bin/env bash
# The land-pass record of scripts/land-check.sh. Sourced, never run.

# Writes .git/land-pass/<sha> here and in a local origin too (clone.sh clones): the push leaves
# the main checkout, which never sees the clone's .git. The sha survives the fetch home.
record_land_pass() {
  local sha url dir
  sha=$(git rev-parse HEAD)
  url=$(git remote get-url origin 2>/dev/null || true)
  for dir in "$PWD" "$url"; do
    dir=$(git -C "$dir" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || continue
    mkdir -p "$dir/land-pass"
    date -u +%FT%TZ >"$dir/land-pass/$sha"
  done
}

land_pass_self_test() {
  # A pass in a clone is recorded in its local origin, and a remote origin gets none.
  local o c s
  o=$(mktemp -d) c=$(mktemp -d)
  git init -q -b main "$o"
  empty_commit "$o" "feat(x): base"
  git clone -q --no-local "$o" "$c/r"
  (cd "$c/r" && record_land_pass)
  s=$(git -C "$c/r" rev-parse HEAD)
  [[ -f $o/.git/land-pass/$s ]] || {
    echo "self-test: a pass in a clone never reached its origin" >&2
    exit 1
  }
  git -C "$c/r" remote set-url origin https://example.invalid/x.git
  empty_commit "$c/r" "feat(x): two"
  (cd "$c/r" && record_land_pass)
  s=$(git -C "$c/r" rev-parse HEAD)
  [[ -f $c/r/.git/land-pass/$s && ! -f $o/.git/land-pass/$s ]] || {
    echo "self-test: a remote origin got a record or the clone got none" >&2
    exit 1
  }
  rm -rf "$o" "$c"
}
