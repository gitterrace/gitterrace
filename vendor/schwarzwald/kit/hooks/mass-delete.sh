#!/usr/bin/env bash
# reference-transaction arm: refuse any branch update whose new commit drops more than a fifth of
# the old commit's files (a tree of more than 50 files only).
#
# pre-commit sees only `git commit`. This arm sees every ref update: a commit made with
# --no-verify, commit-tree + update-ref, reset, rebase, merge. A tree loses most of the repository
# through one of those, so the check sits here, once.
# <prefix>ALLOW_MASS_DELETE=1 lets a deliberate large deletion through. The prefix is
# schwarzwald/config/lint.toml [commit] allow_prefix (default SCHWARZWALD_).
set -u
[[ ${1:-} == prepared ]] || exit 0
prefix=SCHWARZWALD_
f=schwarzwald/config/lint.toml
if [[ -f ${f} ]]; then
  v=$(awk '/^\[/ { on = ($0 == "[commit]"); next }
    on && $1 == "allow_prefix" && $2 == "=" { gsub(/^[^"]*"|"[^"]*$/, ""); print; exit }' "${f}")
  prefix=${v:-${prefix}}
fi
# Only a shell name: bash evaluates an array subscript in ${!x}, so any other value runs code.
[[ ${prefix} =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] || prefix=SCHWARZWALD_
allow="${prefix}ALLOW_MASS_DELETE"
[[ ${!allow:-0} == 1 ]] && exit 0
zero=0000000000000000000000000000000000000000
status=0
while read -r old new ref; do
  [[ ${ref} == refs/heads/* ]] || continue
  [[ ${new} == "${zero}" ]] && continue
  # git passes zeros for `old` whenever the caller did not pin it: the branch's tip is the real before.
  if [[ ${old} == "${zero}" ]]; then
    old=$(git rev-parse -q --verify "${ref}" 2>/dev/null) || continue
  fi
  [[ ${old} == "${new}" ]] && continue
  [[ $(git cat-file -t "${old}" 2>/dev/null) == commit && $(git cat-file -t "${new}" 2>/dev/null) == commit ]] || continue
  before=$(git ls-tree -r --name-only "${old}" | wc -l | tr -d ' ')
  after=$(git ls-tree -r --name-only "${new}" | wc -l | tr -d ' ')
  if ((before > 50 && after * 5 < before * 4)); then
    {
      printf 'reference-transaction: refused %s: the new commit has %s files, the old one %s (%s deleted).\n' \
        "${ref}" "${after}" "${before}" "$((before - after))"
      if [[ -n ${GIT_INDEX_FILE:-} ]]; then
        printf '            GIT_INDEX_FILE=%s is set: a pathspec commit builds a temporary index, and a hook\n' "${GIT_INDEX_FILE}"
        printf '            or script that ran git without `env -u GIT_INDEX_FILE` overwrote it. Fix that script.\n'
      fi
      printf '            A commit from an emptied index? Repair the index with `git read-tree HEAD` and commit again.\n'
      printf '            A deliberate mass deletion: %s=1.\n' "${allow}"
    } >&2
    status=1
  fi
done
exit "${status}"
