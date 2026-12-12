#!/usr/bin/env bash
# reference-transaction arm: in the one checkout that takes landings, main moves only by the land
# tool's fast-forward. Opt-in, in two parts, the same two the pre-commit landing check reads:
#   1. the product sets MAIN_CHECKOUT_LANDS_ONLY=1 in its tracked schwarzwald/config/guards.env;
#   2. the checkout marks itself once: git config --local landing.target "$(git rev-parse --show-toplevel)".
# The marker lives in that checkout's own .git/config, so a clone never inherits it and is never
# refused. A linked worktree shares the marker, so main is guarded there too.
#
# pre-commit sees only `git commit`. This arm sees every update of refs/heads/<main>: a commit made
# with --no-verify, commit-tree + update-ref, reset, rebase, merge, a delete. In the marked checkout
# an update is refused unless land.sh left a one-time token in the git dir (main-guard-token:
# "<new sha> <ref> <expiry epoch>") that names this exact new sha and ref, has not expired, and the
# new tip descends from the old one. The hook empties the token as it accepts it, so it works once.
# An environment variable would be forgeable by any caller. This guards against mistakes, not
# against a determined writer of .git: whoever can write the token can write the ref.
# It also fails open when the hook is not installed (no shim, core.hooksPath unset) or hooks are
# bypassed (core.hooksPath pointed elsewhere, a ref written without git).
# <prefix>ALLOW_MAIN_UPDATE=1 lets a deliberate update through. The prefix is schwarzwald/config/lint.toml
# [commit] allow_prefix (default SCHWARZWALD_), the branch is [commit] main (default main).
set -u
[[ ${1:-} == prepared ]] || exit 0
common=$(git rev-parse --git-common-dir 2>/dev/null) || exit 0
common=$(cd "${common}" 2>/dev/null && pwd -P) || exit 0
target=$(git config --local landing.target 2>/dev/null || true)
[[ -n ${target} ]] || exit 0
[[ $(cd "${target}" 2>/dev/null && pwd -P) == "$(dirname "${common}")" ]] || exit 0
env_file="${target}/schwarzwald/config/guards.env"
[[ -f ${env_file} ]] || exit 0
# Read through the guards' own loader, so every spelling the config shape allows counts.
# shellcheck source=/dev/null
. "$(dirname "${BASH_SOURCE[0]}")/../guards/config.sh" || {
  echo "main-guard: cannot load guards/config.sh beside it" >&2
  exit 1
}
guard_config_value "${env_file}" MAIN_CHECKOUT_LANDS_ONLY
[[ ${GUARD_CONFIG_VALUE} == 1 ]] || exit 0
prefix=SCHWARZWALD_ main=main
f="${target}/schwarzwald/config/lint.toml"
if [[ -f ${f} ]]; then
  read_key() {
    awk -v k="$1" '/^\[/ { on = ($0 == "[commit]"); next }
      on && $1 == k && $2 == "=" { gsub(/^[^"]*"|"[^"]*$/, ""); print; exit }' "${f}"
  }
  v=$(read_key allow_prefix)
  prefix=${v:-${prefix}}
  v=$(read_key main)
  main=${v:-${main}}
fi
# Only a shell name: bash evaluates an array subscript in ${!x}, so any other value runs code.
[[ ${prefix} =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] || prefix=SCHWARZWALD_
allow="${prefix}ALLOW_MAIN_UPDATE"
[[ ${!allow:-0} == 1 ]] && exit 0
zero=0000000000000000000000000000000000000000
status=0
token="${common}/main-guard-token" token_why=""
# token_ok <sha> <ref>: the token names exactly this update and is fresh. Left unspent when not.
token_ok() {
  local tsha tref texp
  token_why="no token"
  [[ -s ${token} ]] || return 1
  read -r tsha tref texp <"${token}" || return 1
  token_why="token is for another update"
  [[ ${tsha} == "$1" && ${tref} == "$2" ]] || return 1
  token_why="token expired"
  [[ ${texp} =~ ^[0-9]+$ ]] && (($(date +%s) <= texp)) || return 1
  return 0
}
while read -r old new ref; do
  [[ ${ref} == "refs/heads/${main}" ]] || continue
  # git passes zeros for `old` whenever the caller did not pin it: the branch's tip is the real before.
  if [[ ${old} == "${zero}" ]]; then
    old=$(git rev-parse -q --verify "${ref}" 2>/dev/null) || old=${zero}
  fi
  [[ ${old} == "${new}" ]] && continue
  why=""
  if [[ ${new} == "${zero}" ]]; then
    why="a delete of ${main}"
  elif ! token_ok "${new}" "${ref}"; then
    why="an update of ${main} without a valid land token (${token_why})"
  elif [[ ${old} != "${zero}" ]] && ! git merge-base --is-ancestor "${old}" "${new}" 2>/dev/null; then
    why="a non-fast-forward update of ${main}"
  fi
  if [[ -z ${why} ]]; then
    [[ ${new} == "${zero}" ]] || : >"${token}" # spend it: one update only
    continue
  fi
  {
    printf 'main-guard: refused %s. This checkout takes landings only (MAIN_CHECKOUT_LANDS_ONLY=1, landing.target set).\n' "${why}"
    printf '            Commit in a lane clone and land it with land.sh. A deliberate update: %s=1.\n' "${allow}"
  } >&2
  status=1
done
exit "${status}"
