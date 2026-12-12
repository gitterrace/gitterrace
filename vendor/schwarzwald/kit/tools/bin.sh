#!/usr/bin/env bash
# Remove a clone, a target dir or a scratch run so that it can be taken back for a day.
#
#   tools/bin.sh PATH...      move each PATH into the bin, then purge old bin entries
#   tools/bin.sh --purge      purge only
#   tools/bin.sh --list       print the bin's entries, oldest first, with their size
#
# The bin is .wt/.trash/ of the repo PATH sits in (the main checkout for a clone under .wt/), so
# the move is a rename on the same disk and costs nothing. Each entry is <name>-<epoch>. Every call
# purges the entries moved in more than BIN_KEEP_HOURS ago (default 24): a removal can be taken
# back for a day, and after that the space comes back on its own.
#
# Never ~/.Trash: nothing empties it, and agents once filled it with 1.7 TB of clones and targets.
# A PATH outside a git repo, the repo root itself, a path inside .git, or the bin itself is refused.
#
# Exit: 0 done, 1 a PATH was refused or could not be moved, 2 bad arguments.
set -euo pipefail
export GIT_PAGER=cat PAGER=cat  # a pager on a terminal blocks a tool nobody is watching
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE

keep_min=$((${BIN_KEEP_HOURS:-24} * 60))

die() {
    echo "bin.sh: $*" >&2
    exit 2
}

# root_of <path>: the main checkout holding <path>. A clone's own .git is a dir too, so the walk
# goes up from the path's parent and stops at the first checkout that is not under a .wt/.
root_of() {
    local d top
    d=$(cd "$(dirname "$1")" && pwd -P) || return 1
    top=$(git -C "$d" rev-parse --show-toplevel 2>/dev/null) || return 1
    while case "$top" in */.wt/*) true ;; *) false ;; esac; do
        top=$(git -C "${top%%/.wt/*}" rev-parse --show-toplevel 2>/dev/null) || return 1
    done
    printf '%s\n' "$top"
}

# purge <bin>: remove the entries moved in more than keep_min minutes ago. A read-only file (a
# cargo registry copy, a git object) is made writable first, or rm leaves the entry half there.
purge() {
    local bin=$1 e
    [ -d "$bin" ] || return 0
    while IFS= read -r e; do
        [ -n "$e" ] || continue
        chmod -R u+w "$e" 2>/dev/null || true
        rm -rf "$e" && echo "purged ${e##*/}"
    done < <(
        # -mmin +0 skips an entry under a minute old: a keep of 0 means every entry.
        if [ "$keep_min" -eq 0 ]; then
            find "$bin" -mindepth 1 -maxdepth 1
        else
            find "$bin" -mindepth 1 -maxdepth 1 -mmin "+$keep_min"
        fi
    )
}

here_bin() {
    local top
    top=$(root_of "$PWD/.") || die "not inside a git repo"
    printf '%s/.wt/.trash\n' "$top"
}

[ $# -gt 0 ] || die "usage: bin.sh PATH... | --purge | --list"
case "$1" in
    --purge)
        purge "$(here_bin)"
        exit 0
        ;;
    --list)
        bin=$(here_bin)
        [ -d "$bin" ] || exit 0
        find "$bin" -mindepth 1 -maxdepth 1 -print0 | xargs -0 ls -dtr | while IFS= read -r e; do
            printf '%s\t%s\n' "$(du -sh "$e" 2>/dev/null | cut -f1)" "${e##*/}"
        done
        exit 0
        ;;
    -*) die "unknown option $1" ;;
esac

rc=0
bins=()
for p in "$@"; do
    p=${p%/}
    if [ ! -e "$p" ] && [ ! -L "$p" ]; then
        echo "bin.sh: $p does not exist" >&2
        rc=1
        continue
    fi
    abs=$(cd "$(dirname "$p")" && pwd -P)/$(basename "$p")
    top=$(root_of "$abs") || {
        echo "bin.sh: $p is not inside a git repo, refused" >&2
        rc=1
        continue
    }
    bin=$top/.wt/.trash
    case "$abs" in
        "$top" | "$top/.git" | "$top"/.git/* | */.git | */.git/*)
            echo "bin.sh: $p is a repo root or inside .git, refused" >&2
            rc=1
            continue
            ;;
        "$bin" | "$bin"/*)
            echo "bin.sh: $p is the bin itself, refused" >&2
            rc=1
            continue
            ;;
    esac
    mkdir -p "$bin"
    dest=$bin/$(basename "$abs")-$(date +%s)
    while [ -e "$dest" ]; do dest=$dest-x; done
    if mv "$abs" "$dest"; then
        # mv keeps the old mtime, and the purge reads it: stamp the move time on the entry.
        touch "$dest"
        echo "binned $p (.wt/.trash/${dest##*/}, purged after ${keep_min} min)"
        bins+=("$bin")
    else
        rc=1
    fi
done
for b in $(printf '%s\n' "${bins[@]+"${bins[@]}"}" | sort -u); do purge "$b"; done
exit "$rc"
