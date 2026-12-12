#!/usr/bin/env bash
# main-guard.sh as a reference-transaction arm: in the one checkout marked landing.target, with
# MAIN_CHECKOUT_LANDS_ONLY=1, main moves only by a fast-forward that land.sh blessed with a one-time
# token in the git dir (exact sha and ref, short expiry). A direct commit (even --no-verify), a reset, a force update and a delete are
# refused. A clone, other branches and a checkout without the flag or marker are never touched.
#
#   bash hooks/main-guard_test.sh
#   HOOK=/usr/bin/true bash hooks/main-guard_test.sh   # must FAIL
set -uo pipefail
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_PREFIX GIT_COMMON_DIR SCHWARZWALD_ALLOW_MAIN_UPDATE PRODUCT_ALLOW_MAIN_UPDATE
HOOK="${HOOK:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/main-guard.sh}"
HOOK="$(cd "$(dirname "${HOOK}")" && pwd)/$(basename "${HOOK}")"
. "$(dirname "${BASH_SOURCE[0]}")/../tools/test-sandbox.sh"
sandbox_make main-guard-test
sandbox_enter --multi
d=$SANDBOX_REPO
git -C "$d" init -q -b main
install_hook() {
  mkdir -p "$1/.git/hooks"
  printf '#!/usr/bin/env bash\nexec bash %q "$@"\n' "$HOOK" >"$1/.git/hooks/reference-transaction"
  chmod +x "$1/.git/hooks/reference-transaction"
}
g() { git -c user.name=t -c user.email=t@example.invalid "$@"; }
mkdir -p "$d/schwarzwald/config"
echo 'MAIN_CHECKOUT_LANDS_ONLY="1"' >"$d/schwarzwald/config/guards.env"
echo a >"$d/a"
git -C "$d" add a
g -C "$d" commit -qm base # no hook and no marker yet: the first commits land
g -C "$d" commit -q --allow-empty -m two
install_hook "$d"
git -C "$d" config --local landing.target "$d"
cd "$d" || exit 1
fail=0
# moves <label> <yes|no> <ref> <cmd...>: did <ref> move?
moves() {
  local label=$1 want=$2 ref=$3 before after got=no
  shift 3
  before=$(git rev-parse -q --verify "$ref" || echo none)
  "$@" >/dev/null 2>&1
  after=$(git rev-parse -q --verify "$ref" || echo none)
  [[ $before != "$after" ]] && got=yes
  if [[ $got == "$want" ]]; then echo "ok   $label"; else
    echo "FAIL $label ($ref moved: $got, want $want)"
    fail=1
  fi
}
M=refs/heads/main
tip=$(git rev-parse HEAD)
moves "a direct commit on main is refused" no $M g commit -q --allow-empty -m direct
moves "a --no-verify commit on main is refused" no $M g commit -q --no-verify --allow-empty -m direct
moves "a reset --hard on main is refused" no $M git reset -q --hard HEAD~1
rew=$(g commit-tree "$tip^{tree}" -m rewrite)
moves "a force update-ref is refused" no $M git update-ref $M "$rew"
moves "a delete of main is refused" no $M git update-ref -d $M
ff=$(g commit-tree "$tip^{tree}" -p "$tip" -m ff)
tok=$(git rev-parse --git-common-dir)/main-guard-token
bless() { printf '%s %s %s\n' "$1" "$2" "$3" >"$tok"; } # sha ref expiry
now=$(date +%s)
moves "an ff update with no token is refused" no $M git update-ref $M "$ff"
moves "the env var alone is refused" no $M env LAND_TOOL=1 git update-ref $M "$ff"
bless "$rew" $M $((now + 60))
moves "a token for another sha is refused" no $M git update-ref $M "$ff"
bless "$ff" refs/heads/other $((now + 60))
moves "a token for another ref is refused" no $M git update-ref $M "$ff"
bless "$ff" $M $((now - 5))
moves "an expired token is refused" no $M git update-ref $M "$ff"
bless "$rew" $M $((now + 60))
moves "a token for a non-ff update is refused" no $M git update-ref $M "$rew"
bless "$tip" $M $((now + 60))
moves "a token does not allow a reset" no $M git reset -q --hard HEAD~1
bless "$ff" $M $((now + 60))
moves "a valid token lands the ff update" yes $M git update-ref $M "$ff"
ff2=$(g commit-tree "$ff^{tree}" -p "$ff" -m ff2)
moves "a spent token is refused the next update" no $M git update-ref $M "$ff2"
bless "$ff2" $M $((now + 60))
moves "a fresh token lands the next update" yes $M git update-ref $M "$ff2"
tip=$ff2
moves "the override lets a deliberate update through" yes $M env SCHWARZWALD_ALLOW_MAIN_UPDATE=1 git update-ref $M "$rew"
SCHWARZWALD_ALLOW_MAIN_UPDATE=1 git update-ref $M "$ff"
git branch -q other "$tip"
moves "another branch is not touched" yes refs/heads/other git update-ref refs/heads/other "$ff"
# A product prefix names the override.
printf '[commit]\nallow_prefix = "PRODUCT_"\n' >"$d/schwarzwald/config/lint.toml"
moves "the default prefix no longer names the override" no $M env SCHWARZWALD_ALLOW_MAIN_UPDATE=1 git update-ref $M "$tip"
moves "the product prefix names the override" yes $M env PRODUCT_ALLOW_MAIN_UPDATE=1 git update-ref $M "$tip"
rm "$d/schwarzwald/config/lint.toml"
# Flag off: nothing fires.
echo 'MAIN_CHECKOUT_LANDS_ONLY="0"' >"$d/schwarzwald/config/guards.env"
moves "flag off, a direct commit lands" yes $M g commit -q --allow-empty -m free
echo 'MAIN_CHECKOUT_LANDS_ONLY="1"' >"$d/schwarzwald/config/guards.env"
# A linked worktree of the primary shares the marker, so main is guarded there too.
git worktree add -q "$SANDBOX/wt" -b side 2>/dev/null
(
  cd "$SANDBOX/wt" || exit 1
  moves "a linked worktree: update-ref of main is refused" no $M git update-ref $M "$(git commit-tree "HEAD^{tree}" -m rw)"
  moves "a linked worktree: its own branch commit lands" yes refs/heads/side g commit -q --allow-empty -m w
) || fail=1
# A clone: the marker lives in the primary's own .git/config, so the clone never has it.
c="$SANDBOX/clone"
git clone -q --no-local "$d" "$c"
install_hook "$c"
mkdir -p "$c/schwarzwald/config"
cp "$d/schwarzwald/config/guards.env" "$c/schwarzwald/config/"
(
  cd "$c" || exit 1
  moves "a clone: a direct commit on main lands" yes $M g commit -q --allow-empty -m inclone
  moves "a clone: a reset on main lands" yes $M git reset -q --hard HEAD~1
  moves "a clone: a force update lands" yes $M git update-ref $M "$(git commit-tree "HEAD^{tree}" -m rw)"
  git switch -q -c lane
  moves "a clone: a lane commit lands" yes refs/heads/lane g commit -q --allow-empty -m lane
) || fail=1
exit "$fail"
