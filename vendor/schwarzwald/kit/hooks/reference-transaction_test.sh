#!/usr/bin/env bash
# The kit reference-transaction hook runs both arms. mass-delete.sh: a branch update whose tree
# drops more than a fifth of the files is refused on every path (commit, update-ref), a small
# deletion and a small tree pass, and the product prefix names the override. commit-dates.sh stays
# reachable through the same file.
#
#   bash hooks/reference-transaction_test.sh
#   HOOK=/usr/bin/true bash hooks/reference-transaction_test.sh   # must FAIL
set -uo pipefail
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_PREFIX GIT_COMMON_DIR SCHWARZWALD_ALLOW_OLD_DATES SCHWARZWALD_ALLOW_MASS_DELETE
HOOK="${HOOK:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/reference-transaction}"
HOOK="$(cd "$(dirname "${HOOK}")" && pwd)/$(basename "${HOOK}")"
. "$(dirname "${BASH_SOURCE[0]}")/../tools/test-sandbox.sh"
sandbox_make reference-transaction-test
sandbox_enter --multi
d=$SANDBOX_REPO
git -C "$d" init -q -b main
mkdir -p "$d/.git/hooks"
printf '#!/usr/bin/env bash\nexec bash %q "$@"\n' "$HOOK" >"$d/.git/hooks/reference-transaction"
chmod +x "$d/.git/hooks/reference-transaction"
cd "$d" || exit 1
g() { git -c user.name=t -c user.email=t@example.invalid "$@"; }
fail=0
lands() {
  local label=$1 want=$2 ref=${REF:-refs/heads/main} before after got
  shift 2
  before=$(git rev-parse -q --verify "$ref" || echo none)
  "$@" >/dev/null 2>&1
  after=$(git rev-parse -q --verify "$ref" || echo none)
  got=no
  [[ $before != "$after" ]] && got=yes
  if [[ $got == "$want" ]]; then echo "ok   $label"; else
    echo "FAIL $label ($ref moved: $got, want $want)"
    fail=1
  fi
}
mkdir big
for i in $(seq 1 60); do echo "$i" >"big/f$i"; done
git add big
lands "the first commit lands" yes g commit -qm base
for i in $(seq 1 5); do git rm -q "big/f$i"; done
lands "deleting 5 of 60 files lands" yes g commit -qm small
git rm -q -r big
lands "deleting every file is refused" no g commit -qm wipe
git reset -q --hard HEAD >/dev/null 2>&1
git rm -q big/f6 big/f7 big/f8 big/f9 big/f10 big/f11 big/f12 big/f13 big/f14 big/f15 big/f16 big/f17
lands "deleting 12 of 55 files is refused" no g commit -qm medium
git reset -q --hard HEAD >/dev/null 2>&1
tip=$(git rev-parse HEAD)
empty=$(g commit-tree "$(git hash-object -t tree /dev/null)" -p "$tip" -m empty)
lands "update-ref to an empty tree is refused" no git update-ref refs/heads/main "$empty"
lands "the override lets a deliberate deletion through" yes env SCHWARZWALD_ALLOW_MASS_DELETE=1 git update-ref refs/heads/main "$empty"
git update-ref refs/heads/main "$tip" 2>/dev/null || SCHWARZWALD_ALLOW_MASS_DELETE=1 git update-ref refs/heads/main "$tip"
git reset -q --hard "$tip" >/dev/null 2>&1
mkdir -p schwarzwald/config
printf '[commit]\nallow_prefix = "PRODUCT_"\n' >schwarzwald/config/lint.toml
lands "the product prefix names the override" yes env PRODUCT_ALLOW_MASS_DELETE=1 git update-ref refs/heads/main "$empty"
lands "the default prefix no longer names it" no env SCHWARZWALD_ALLOW_MASS_DELETE=1 git update-ref refs/heads/main "$tip^{tree}"
SCHWARZWALD_ALLOW_MASS_DELETE=1 PRODUCT_ALLOW_MASS_DELETE=1 git update-ref refs/heads/main "$tip"
old=$(GIT_AUTHOR_DATE="2026-01-01T10:00:00" g commit-tree "$tip^{tree}" -p "$tip" -m lane)
lands "the date arm still refuses an old author date" no git update-ref refs/heads/main "$old"
git branch -q other "$tip"
REF=refs/heads/other lands "a mass deletion on another branch is refused too" no git update-ref refs/heads/other "$empty"
exit "$fail"
