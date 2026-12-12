#!/usr/bin/env bash
# Installs a list of Ubuntu packages on a CI runner from a .deb cache, so a slow mirror costs a
# run once, not every run. Every apt install in the workflows goes through here
# (scripts/lint/net-timeout-check.py refuses one that does not), by way of the apt composite action.
#
#   apt-run.sh list <name> <file>       the packages of list <name>, one a line, into <file>:
#                                       deploy/apt/<name>.txt, or for `browser` the ones
#                                       Playwright's install-deps would install (its own
#                                       --dry-run, so there is no copy to drift)
#   apt-run.sh foreign <dir>            sets aside the apt sources in <dir> that name no Ubuntu
#                                       archive (what `install` does before each index refresh)
#   apt-run.sh install <cache> <file>   from <cache> alone when every .deb is there, else from
#                                       the runner's mirror, then once from archive.ubuntu.com
#
# apt resolves each package's version from the runner image's own indexes and takes a .deb
# from <cache> only when it is that exact file (name, version and checksum), so a cache restored
# from another image version is a hint, never forced: what differs is downloaded. TEST_APT_HIT
# (exact, nearest or miss, from the cache restore) and the count of .debs fetched go to the
# summary, so each job shows which it got.
#
# The lists the runner image ships for third parties (packages.microsoft.com and the like) hold
# nothing these installs need, yet one 403 or an unsigned release there fails the whole index
# refresh. Before it they are set aside (renamed, logged); an Ubuntu source that fails still
# fails the attempt, and so the run.
#
# Each attempt's time goes to the job summary, so a slow mirror shows on the run page. One
# network attempt gets TEST_APT_TRY_SECONDS (default 210, under half of the gate's 8 minute
# step), so the retry fits in the caller's timeout-minutes.
set -euo pipefail

per_try=${TEST_APT_TRY_SECONDS:-210}
summary=${GITHUB_STEP_SUMMARY:-/dev/null}
log() { echo "apt: $*" | tee -a "$summary"; }

# Renames each source file in $1 that names no Ubuntu archive, so apt skips it.
set_aside_foreign() {
  local dir=$1 f
  for f in "$dir"/*.sources "$dir"/*.list; do
    [ -f "$f" ] || continue
    local ubuntu='ubuntu\.com|ubuntu-ports|mirror\+file'
    if ! grep -Eqi "^(URIs:|deb(-src)?[[:space:]]).*($ubuntu)" "$f"; then
      ${TEST_APT_SUDO-sudo} mv "$f" "$f.disabled"
      log "set aside $(basename "$f"): it names no Ubuntu archive"
    fi
  done
}

case "${1:-}" in
list)
  name=${2:?usage: apt-run.sh list <name> <file>}
  out=${3:?usage: apt-run.sh list <name> <file>}
  if [ "$name" = browser ]; then
    # "Missing system dependencies (N):" then one indented name a line (and exit 1), or "All
    # system dependencies are installed.". Anything else is an output this cannot read: fail,
    # so a changed Playwright never turns into an empty list that installs nothing.
    dry=$(node node_modules/playwright-core/cli.js install-deps --dry-run \
      chromium webkit firefox 2>&1 || true)
    if grep -q '^All system dependencies are installed' <<<"$dry"; then
      : >"$out"
    elif grep -q '^Missing system dependencies' <<<"$dry"; then
      sed -n 's/^  \([a-z0-9][a-z0-9.+:-]*\)$/\1/p' <<<"$dry" | sort -u >"$out"
    else
      echo "apt: install-deps --dry-run said something else:" >&2
      echo "$dry" >&2
      exit 1
    fi
  else
    src="deploy/apt/$name.txt"
    [ -f "$src" ] || {
      echo "apt: no list $src" >&2
      exit 2
    }
    grep -v '^\s*\(#\|$\)' "$src" | sort -u >"$out"
  fi
  echo "apt: list $name has $(wc -l <"$out" | tr -d ' ') packages"
  exit 0
  ;;
foreign)
  set_aside_foreign "${2:?usage: apt-run.sh foreign <dir>}"
  exit 0
  ;;
install) ;;
*)
  echo "usage: apt-run.sh list <name> <file> | foreign <dir> | install <cache> <file>" >&2
  exit 2
  ;;
esac

cache=${2:?usage: apt-run.sh install <cache> <file>}
mapfile -t pkgs <"${3:?usage: apt-run.sh install <cache> <file>}"
if ((${#pkgs[@]} == 0)); then
  log "none to install"
  exit 0
fi

sudo mkdir -p "$cache/partial"
opts=(-o "Dir::Cache::Archives=$cache" -o Acquire::Retries=2 -y --no-install-recommends)
hit=${TEST_APT_HIT:-miss}
debs() { find "$cache" -maxdepth 1 -name '*.deb' | wc -l | tr -d ' '; }
before=$(debs)

finish() {
  # The caller saves the cache; apt leaves its lock and partial files root-owned.
  sudo rm -rf "$cache/partial" "$cache/lock"
  sudo chown -R "$(id -u):$(id -g)" "$cache"
}

t0=$SECONDS
if sudo apt-get install "${opts[@]}" --no-download "${pkgs[@]}" >/dev/null 2>&1; then
  log "list of ${#pkgs[@]}: $hit cache, 0 .debs downloaded, $((SECONDS - t0)) s"
  finish
  exit 0
fi

try() {
  local mirror=$1 t0=$SECONDS where=${1:-"the runner's mirror"}
  if [ -n "$mirror" ]; then
    # Hosted runners read the mirror from a list (mirror+file:/etc/apt/apt-mirrors.txt), not
    # the sources alone; both are pointed at the other mirror, or the retry asks the same one.
    sudo sed -i -E "s#https?://[a-z0-9.-]*archive\.ubuntu\.com/ubuntu/?#$mirror/#g" \
      /etc/apt/apt-mirrors.txt /etc/apt/sources.list.d/*.sources /etc/apt/sources.list \
      2>/dev/null || true
    sudo sed -i -E "s#mirror\+file:/etc/apt/apt-mirrors\.txt#$mirror#g" \
      /etc/apt/sources.list.d/*.sources /etc/apt/sources.list 2>/dev/null || true
  fi
  set_aside_foreign /etc/apt/sources.list.d
  # One bound for the whole attempt, index refresh and downloads together.
  if timeout "$per_try" bash -c 'sudo apt-get update -q && sudo apt-get install "$@"' _ \
    "${opts[@]}" "${pkgs[@]}"; then
    log "list of ${#pkgs[@]}: $hit cache, $(($(debs) - before)) .debs downloaded from $where," \
      "$((SECONDS - t0)) s"
    return 0
  fi
  log "the attempt on $where failed or ran out after $((SECONDS - t0)) s"
  return 1
}

try "" || try "http://archive.ubuntu.com/ubuntu"
finish
