#!/usr/bin/env bash
# candidate-run.sh [<ref-name>]: on a release-gate branch, tag HEAD with the candidate version.
# `make release-gate` pushes the candidate to release-gate/v<x.y.z>-<sha12> and hosted CI runs
# there. A RETAG leaves the old v<x.y.z> on the remote, and the checkout fetches it, so
# CONV-CHANGELOG would read the stale tag and always be red. The local tag set to HEAD is what
# the lint must see. Any other ref name changes nothing.
# Usage: candidate-run.sh [ref-name] | --self-test
set -euo pipefail
self=$(cd "$(dirname "$0")" && pwd)/$(basename "$0")

ref_tag() {
  local name=$1
  if [[ $name =~ ^release-gate/(v[0-9]+\.[0-9]+\.[0-9]+)-[0-9a-f]{12}$ ]]; then
    echo "${BASH_REMATCH[1]}"
  fi
}

self_test() {
  local tmp fails=0 t
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' RETURN
  export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
  git init -q -b main "$tmp/r"
  git -C "$tmp/r" config user.name t
  git -C "$tmp/r" config user.email t@t
  git -C "$tmp/r" commit -q --allow-empty -m a
  git -C "$tmp/r" tag v1.0.0
  git -C "$tmp/r" commit -q --allow-empty -m b
  want() { [ "$2" = "$3" ] || {
    echo "candidate-run self-test: $1: got '$3', want '$2'" >&2
    fails=$((fails + 1))
  }; }
  (cd "$tmp/r" && bash "$self" release-gate/v1.0.0-0123456789ab)
  want "a release-gate branch moves the stale tag to HEAD" \
    "$(git -C "$tmp/r" rev-parse HEAD)" "$(git -C "$tmp/r" rev-parse v1.0.0)"
  git -C "$tmp/r" commit -q --allow-empty -m c
  (cd "$tmp/r" && bash "$self" main)
  (cd "$tmp/r" && bash "$self" release-gate/0123456789ab)
  t=$(git -C "$tmp/r" rev-parse v1.0.0)
  want "another ref leaves the tag alone" "$(git -C "$tmp/r" rev-parse HEAD~1)" "$t"
  [ "$fails" -eq 0 ] || exit 1
  echo "candidate-run self-test: ok"
}

case "${1:-}" in
--self-test) self_test ;;
*)
  tag=$(ref_tag "${1:-${GITHUB_REF_NAME:-}}")
  [ -z "$tag" ] || git tag -f "$tag" HEAD
  ;;
esac
