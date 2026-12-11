#!/usr/bin/env bash
# Make a lane's clone, the one way every product makes one.
#
#   bash vendor/schwarzwald/kit/tools/clone.sh <label> [--repo <repo>] [--rev <rev>]
#
# Clones <repo> (default: the checkout the cwd is in) to <repo>/<dir>/<label> with
# `git clone --no-local`, where <dir> is GUARD_WORKTREE_DIR from the product's guards.env
# (default .wt, which the product git-ignores). The clone gets a branch named <label> at <rev>
# (default: the repo's HEAD), and core.hooksPath set to the repo's own core.hooksPath, else scripts/hooks or
# .githooks, whichever the repo has. It records lane.source and lane.hooks in the clone's config:
# the marker a workspace checker reads. A fresh clone has no hooksPath, so without that step commit-msg and
# pre-commit never run in it. The guards block a `git commit` in such a clone, and a clone
# or a `git worktree add` made any other way.
#
# A <rev> that is a remote-tracking ref (origin/main) is fetched from its remote first, bounded
# by CLONE_FETCH_TIMEOUT seconds (default 60), because the checkout's copy of it can lag. The
# clone then gets that remote's refs too, so its origin/* sees what was pushed. A failed or
# timed-out fetch refuses rather than starting from a stale tip.
#
# Refused: a label that is not lowercase kebab, a path that already exists, a repo that is
# itself a lane clone (clone the main checkout), and a disk below the floor. The last line
# printed is the clone's path.
set -euo pipefail
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
usage() { sed -n '2,20s/^# \{0,1\}//p' "$0" >&2; exit 1; }
label="${1:-}"
[ -n "$label" ] && [ "${label#-}" = "$label" ] || usage
shift
repo="" rev=""
while [ $# -gt 0 ]; do
    case "$1" in
        --repo) repo="${2:?--repo needs a path}"; shift 2 ;;
        --rev) rev="${2:?--rev needs a revision}"; shift 2 ;;
        *) usage ;;
    esac
done
[[ $label =~ ^[a-z0-9][a-z0-9-]*$ ]] ||
    { echo "clone.sh: refused: label '$label' is not lowercase kebab (a-z, 0-9, -)" >&2; exit 1; }
repo="$(git -C "${repo:-$PWD}" rev-parse --show-toplevel)" ||
    { echo "clone.sh: refused: ${repo:-$PWD} is in no git checkout" >&2; exit 1; }
dir=".wt"
env_file="$repo/schwarzwald/config/guards.env"
if [ -f "$env_file" ]; then
    line="$(grep -E '^GUARD_WORKTREE_DIR=' "$env_file" | tail -1 || true)"
    [[ $line =~ \"(\$\{GUARD_WORKTREE_DIR:-)?([^\"\}]+)\}?\" ]] && dir="${BASH_REMATCH[2]}"
fi
dir="${GUARD_WORKTREE_DIR:-$dir}"
case "$repo" in
    */"$dir"/*) echo "clone.sh: refused: $repo is itself a lane clone; clone the main checkout" >&2; exit 1 ;;
esac
dest="$repo/$dir/$label"
[ ! -e "$dest" ] || { echo "clone.sh: refused: $dest exists" >&2; exit 1; }
. "$here/disk-floor.sh"
disk_floor "$repo" "$repo" || exit 1
mkdir -p "$repo/$dir"
remote=""
if full="$(git -C "$repo" rev-parse --symbolic-full-name "${rev:-HEAD}" 2>/dev/null)"; then
    while IFS= read -r r; do
        [ -n "$r" ] && [[ $full == refs/remotes/"$r"/* ]] && remote="$r" && break
    done < <(git -C "$repo" remote)
fi
if [ -n "$remote" ]; then
    limit="${CLONE_FETCH_TIMEOUT:-60}"
    # The fetch carries its own deadline, so no sleeper outlives a quick fetch.
    frc=0
    if command -v timeout >/dev/null 2>&1; then
        timeout "$limit" git -C "$repo" fetch -q "$remote" || frc=$?
    elif command -v gtimeout >/dev/null 2>&1; then
        gtimeout "$limit" git -C "$repo" fetch -q "$remote" || frc=$?
    else
        git -C "$repo" fetch -q "$remote" & fpid=$!
        sleep "$limit" & spid=$!
        # A subshell cannot wait on a sibling: it polls the sleeper, which the parent ends.
        ( while kill -0 "$spid" 2>/dev/null; do sleep 1; done; kill "$fpid" 2>/dev/null ) >/dev/null 2>&1 & wpid=$!
        wait "$fpid" || frc=$?
        kill "$spid" "$wpid" 2>/dev/null || true
        wait "$spid" "$wpid" 2>/dev/null || true
    fi
    [ "$frc" = 0 ] ||
        { echo "clone.sh: refused: fetching remote '$remote' failed or took over ${limit}s (rc=$frc); '${rev}' may be stale" >&2; exit 1; }
fi
git clone -q --no-local "$repo" "$dest"
if [ -n "$remote" ]; then
    git -C "$dest" fetch -q "$repo" "+refs/remotes/$remote/*:refs/remotes/$remote/*"
fi
src="$repo"
[ -z "$remote" ] || src="$dest"
start="$(git -C "$src" rev-parse --verify --end-of-options "${rev:-HEAD}^{commit}")"
git -C "$dest" switch -q -c "$label" "$start"
# Hooks: the repo's own core.hooksPath (a path inside the repo) wins, then the known folders.
hooks=""
own="$(git -C "$repo" config --get core.hooksPath || true)"
for cand in "$own" scripts/hooks .githooks; do
    case "$cand" in "" | /* | ..*) continue ;; esac
    [ -d "$dest/$cand" ] && { hooks="$cand"; break; }
done
if [ -n "$hooks" ]; then
    git -C "$dest" config core.hooksPath "$hooks"
else
    echo "clone.sh: note: $dest has no hooks folder (core.hooksPath, scripts/hooks, .githooks), so no hooks are installed" >&2
fi
# The marker a workspace checker reads: where the clone came from and which hooks it got.
git -C "$dest" config lane.source "$repo"
git -C "$dest" config lane.hooks "${hooks:-none}"
# A repo that pins its tools with mise: trust the clone's mise.toml, or mise refuses to run there.
if [ -f "$dest/mise.toml" ] && command -v mise >/dev/null 2>&1; then
    mise trust -q "$dest/mise.toml" >/dev/null
fi
echo "$dest"
