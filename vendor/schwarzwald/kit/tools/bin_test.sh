#!/usr/bin/env bash
# bin.sh: a removal moves into the repo's .wt/.trash, old entries purge, refusals hold.
#
#   bash tools/bin_test.sh
set -euo pipefail
B="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/bin.sh"
. "$(dirname "${BASH_SOURCE[0]}")/test-sandbox.sh"
sandbox_make bin-test
sandbox_enter
unset GIT_DIR GIT_WORK_TREE
main=$PWD
fail=0
ok() { echo "ok   $1"; }
no() {
    echo "FAIL $1"
    fail=1
}
has() { compgen -G "$1" >/dev/null; }
check() { # check <label> <cmd...>
    local l=$1
    shift
    if "$@"; then ok "$l"; else no "$l"; fi
}

# A landed clone and a target dir in it.
git commit -q --allow-empty -m init
mkdir -p .wt
git clone -q "$main" .wt/done
mkdir -p .wt/done/target/debug
echo x >.wt/done/target/debug/a

out=$(bash "$B" .wt/done/target)
check "a path in a clone bins into main's .wt/.trash" has "$main/.wt/.trash/target-*"
check "the clone's own repo grew no bin" test ! -e .wt/done/.wt/.trash
check "the move says where it went" grep -q "binned .wt/done/target" <<<"$out"

bash "$B" .wt/done >/dev/null
check "a whole clone bins" has "$main/.wt/.trash/done-*"
check "the clone is gone from .wt" test ! -e .wt/done

# The purge reads the move time: an entry moved in just now stays, one stamped old goes, and a
# read-only file inside does not stop it.
fresh=$(compgen -G "$main/.wt/.trash/done-*")
old=$(compgen -G "$main/.wt/.trash/target-*")
chmod a-w "$old/debug/a" "$old/debug"
touch -t 202001010000 "$old"
bash "$B" --purge >/dev/null
check "an entry older than a day is purged, read-only files and all" test ! -e "$old"
check "a fresh entry is kept" test -d "$fresh"
BIN_KEEP_HOURS=0 bash "$B" --purge >/dev/null
check "BIN_KEEP_HOURS=0 purges everything" test ! -e "$fresh"

# Refusals: each leaves its path in place and exits 1.
refused() { # refused <label> <path>
    local rc=0
    bash "$B" "$2" >/dev/null 2>&1 || rc=$?
    if [ "$rc" = 1 ] && [ -e "$2" ]; then ok "$1"; else no "$1 (rc $rc)"; fi
}
refused "the repo root is refused" "$main"
refused "a path in .git is refused" "$main/.git/config"
mkdir -p .wt/.trash
refused "the bin itself is refused" "$main/.wt/.trash"
outside=$(mktemp -d "$SANDBOX/outside.XXXX")
refused "a path outside any repo is refused" "$outside"
rc=0
bash "$B" "$main/nope" 2>/dev/null || rc=$?
check "a missing path exits 1" test "$rc" = 1
rc=0
bash "$B" 2>/dev/null || rc=$?
check "no argument exits 2" test "$rc" = 2

exit "$fail"
