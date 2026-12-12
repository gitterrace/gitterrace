#!/usr/bin/env bash
# Refuse a commit whose author email is not the one this checkout is configured with. A script
# that commits with a forged identity (git -c user.email=, GIT_AUTHOR_*) is not a session. The
# configured email is read with those overrides removed, or the forged one would look configured.
# Nothing configured (a fresh clone) passes. A deliberate foreign author (someone's patch):
# <prefix>ALLOW_FOREIGN_AUTHOR=1. The prefix is schwarzwald/config/lint.toml [commit] allow_prefix.
set -u

prefix=SCHWARZWALD_
f=schwarzwald/config/lint.toml
if [[ -f ${f} ]]; then
  v=$(awk '/^\[/ { on = ($0 == "[commit]"); next }
    on && $1 == "allow_prefix" && $2 == "=" { gsub(/^[^"]*"|"[^"]*$/, ""); print; exit }' "${f}")
  prefix=${v:-${prefix}}
fi
# Only a shell name: bash evaluates an array subscript in ${!x}, so any other value runs code.
[[ ${prefix} =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] || prefix=SCHWARZWALD_
allow="${prefix}ALLOW_FOREIGN_AUTHOR"
[[ ${!allow:-0} == 1 ]] && exit 0

configured=$(env -u GIT_CONFIG_PARAMETERS -u GIT_CONFIG_COUNT -u GIT_AUTHOR_EMAIL -u GIT_COMMITTER_EMAIL \
  git config user.email 2>/dev/null || true)
author=$(git var GIT_AUTHOR_IDENT 2>/dev/null | sed -n 's/.*<\(.*\)>.*/\1/p')
if [[ -n ${configured} && -n ${author} && ${configured} != "${author}" ]]; then
  {
    printf 'author-guard: refused. The commit author is <%s> but this checkout is configured as <%s>.\n' "${author}" "${configured}"
    printf '              A script with a forged identity is committing here: a test belongs in a throwaway repo.\n'
    printf '              A deliberate foreign author: %s=1.\n' "${allow}"
  } >&2
  exit 1
fi
exit 0
