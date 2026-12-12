#!/usr/bin/env bash
# The commit-msg hook refuses a tracker code, a planning label, a process word, a home path, an
# own sha and a subject not in `type(scope): subject`, and lets a plain message, a long hex run
# and a stripped comment line through. It runs in a throwaway repository with no config, so the
# default types apply.
#
#   bash hooks/commit-msg_test.sh
#   HOOK=/path/to/always-pass.sh bash hooks/commit-msg_test.sh   # must FAIL
set -euo pipefail
# Run from a hook, GIT_DIR and GIT_INDEX_FILE are set: the scratch repo would be the real one.
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_PREFIX GIT_COMMON_DIR
HOOK="${HOOK:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/commit-msg}"
HOOK="$(cd "$(dirname "${HOOK}")" && pwd)/$(basename "${HOOK}")" # absolute: the cases cd away
. "$(dirname "${BASH_SOURCE[0]}")/../tools/test-sandbox.sh"
sandbox_make commit-msg-test
sandbox_enter --multi
d=$SANDBOX_REPO
git -C "${d}" init -q
git -C "${d}" -c user.name=t -c user.email=t@example.invalid commit -q --allow-empty -m "init"
own=$(git -C "${d}" rev-parse --short=9 HEAD)
# A product shim (hooks-wiring.py --write) execs $(git rev-parse --show-toplevel)/<kit>/hooks/<hook>,
# which in the sandbox repo is nowhere: give the sandbox that kit, at the same path, so HOOK may be
# the kit hook or a shim.
shim_kit() { # SHIM: copy the kit copy the shim names into the sandbox repo
  local rel src
  rel=$(sed -n 's|^exec "$(git rev-parse --show-toplevel)/\(.*\)" "$@"$|\1|p' "$1")
  if [[ -z ${rel} ]]; then
    # Not a shim: fine for the kit hook or a stand-in, loud for a file that claims to be one.
    if grep -q '^# Kit shim' "$1"; then
      echo "FAIL ${1} says it is a kit shim but has no exec line this test can follow" >&2
      exit 1
    fi
    return 0
  fi
  via_shim=1
  src="$(git -C "$(dirname "$1")" rev-parse --show-toplevel)/${rel}"
  rel=$(dirname "$(dirname "${rel}")")
  mkdir -p "${d}/${rel}"
  cp -R "$(dirname "$(dirname "${src}")")/." "${d}/${rel}/"
}
via_shim=0
shim_kit "${HOOK}"
export COMMIT_MSG_REPO="${d}"
export GIT_EDITOR=: # what git sets for the hook under -m and -F: no editor ran

fail=0
# expect <label> <ok|refused> <message>
expect() {
  local label=$1 want=$2 msg=$3 got=ok rc
  printf '%s\n' "${msg}" >"${d}/msg"
  bash "${HOOK}" "${d}/msg" >/dev/null 2>&1 && rc=0 || rc=$?
  [[ ${rc} == 0 ]] || got=refused
  if [[ ${got} == "${want}" ]]; then printf 'ok   %s\n' "${label}"; else
    printf 'FAIL %s (want %s, rc=%s)\n' "${label}" "${want}" "${rc}"
    fail=1
  fi
}

expect "a plain message passes" ok "fix(web): count code age through one rule"
expect "a code in the subject is refused" refused "fix(web): one strip (#cfdd68)"
expect "a code in the body is refused" refused $'fix: x\n\nSee #a1b2c3 for the ruling.'
expect "a code at the end of a line is refused" refused $'fix: x\n\nfollows #abcdef'
expect "a planning label is refused" refused $'fix(web): hint\n\nMoves G12.'
expect "a process word is refused" refused $'fix(web): hint\n\nAs the coordinator asked.'
expect "a story against an earlier state is refused" refused $'fix(web): hint\n\nThe page no longer lists ties.'
expect "a longer list passes" ok $'fix(web): hint\n\nThe page shows a longer list.'
home="/Users"
expect "a home path is refused" refused "$(printf 'fix: x\n\nbuilt in %s/jdoe/src' "${home}")"
expect "an own sha is refused" refused "$(printf 'fix: x\n\nfollows %s' "${own}")"
expect "a longer hex run is not a code" ok "chore: bump to deadbeefcafe"
# git commit -m and -F keep `#` lines (cleanup whitespace): the hook lints them.
expect "a comment line kept by -m is linted" refused $'fix: y\n\n# see task 1a2b3c, the coordinator'
expect "a leading comment line kept by -m is the subject" refused $'# x\nfix: z'
# The editor's template is stripped by git (cleanup strip), so its lines are not linted.
GIT_EDITOR="vi" expect "a comment line git strips after the editor is skipped" ok $'fix: x\n# Please enter the commit message for your changes. Lines starting\n# with \'#\' will be ignored, and an empty message aborts the commit.\n# see #abcdef'
git -C "${d}" config commit.cleanup strip
expect "commit.cleanup strip skips comment lines" ok $'# note\nfix: x\n# lane 3'
git -C "${d}" config commit.cleanup verbatim
expect "commit.cleanup verbatim lints comment lines" refused $'fix: x\n# lane 3'
git -C "${d}" config --unset commit.cleanup
expect "a scopeless subject passes" ok "docs: state the commit form"
expect "a breaking-change marker passes" ok "feat(web)!: new route"
expect "a free-form subject is refused" refused "Empty states: the copy"
expect "an unknown type is refused" refused "wip: scrolling"
expect "a merge subject passes" ok "Merge branch 'x' into main"
expect "a pull request merge passes" ok "Merge pull request #12 from a/b"
expect "a revert git wrote passes" ok 'Revert "fix: x"'
expect "a fixup git wrote passes" ok "fixup! fix: x"
expect "free text after Merge is refused" refused "Merge anything at all"
expect "free text after fixup! is refused" refused "fixup! wip"
expect "free text after Revert is refused" refused "Revert the scrolling"

# A product's stricter subject rules (lowercase, no trailing period, 72 columns, its own
# types) run in the kit hook: [commit] subject_* and types in lint.toml, and [hooks]
# commit_msg_checks for any other rule. The kit shim alone accepts all of these.
mkdir -p "${d}/schwarzwald/config"
cfg() { printf '%s\n' "$1" >"${d}/schwarzwald/config/lint.toml"; }
expect "kit alone: a capital first letter passes" ok "fix: Add the thing"
expect "kit alone: a trailing period passes" ok "fix: add the thing."
expect "kit alone: a 90 column subject passes" ok "fix: $(printf 'x%.0s' $(seq 85))"
expect "kit alone: the perf type passes" ok "perf: add the thing"
cfg $'[commit]\nsubject_lowercase = true\nsubject_no_period = true\nsubject_max = 72\ntypes = ["feat", "fix", "docs"]'
expect "a product rule refuses a capital first letter" refused "fix: Add the thing"
expect "a product rule refuses a trailing period" refused "fix: add the thing."
expect "a product rule refuses a long subject" refused "fix: $(printf 'x%.0s' $(seq 85))"
expect "a product's own types refuse perf" refused "perf: add the thing"
expect "a product rule still passes a good subject" ok "fix(web): add the thing"
expect "a product rule leaves a git merge subject alone" ok "Merge branch 'Main-Line.' into x"
cfg $'[hooks]\ncommit_msg_checks = ["grep -q WIP \\"$1\\" && exit 1 || exit 0"]'
expect "a product commit_msg_checks command can refuse" refused $'fix: x\n\nWIP body'
expect "a product commit_msg_checks command can pass" ok $'fix: x\n\nDone body'
cfg $'[hooks]\ncommit_msg_checks = ["true\\nexit 1"]'
expect "a multi-line commit_msg_checks command is refused, not flattened" refused $'fix: x\n\nbody'
msgout=$(bash "${HOOK}" "${d}/msg" 2>&1 || true)
if [[ ${msgout} == *"one line"* ]]; then echo "ok   the multi-line refusal says so"; else
  echo "FAIL the multi-line refusal is unclear: ${msgout}"
  fail=1
fi
rm -f "${d}/schwarzwald/config/lint.toml"

# The same hook through a product shim: the text hooks-wiring.py writes, the kit copy in place.
kit=$(cd "$(dirname "${HOOK}")/.." && pwd)
# Only when HOOK is the kit's own hook: a product shim already ran every case above.
if [[ ${via_shim} == 0 && -f ${kit}/hooks/commit-msg ]]; then
  mkdir -p "${d}/vendor/schwarzwald/kit" "${d}/scripts/hooks"
  cp -R "${kit}/." "${d}/vendor/schwarzwald/kit/"
  printf '%s\n' '#!/usr/bin/env bash' \
    '# Kit shim, generated by hooks-wiring.py --write. Product checks go in lint.toml pre_commit_checks.' \
    'exec "$(git rev-parse --show-toplevel)/vendor/schwarzwald/kit/hooks/commit-msg" "$@"' >"${d}/scripts/hooks/commit-msg"
  HOOK="${d}/scripts/hooks/commit-msg"
  expect "through a shim, a plain message passes" ok "fix(web): count code age through one rule"
  expect "through a shim, a code in the subject is refused" refused "fix(web): one strip (#cfdd68)"
fi

exit "${fail}"
