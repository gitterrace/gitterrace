#!/usr/bin/env bash
#
# doctor.sh: the machine's tool health for agent work, as data. One line per check:
#     <ok|warn|missing> <check> <detail> -> <fix command>
# Required tools missing exit 1. Better tools missing are `warn` and never fail.
#
#   doctor.sh              report
#   doctor.sh --install    print the brew line for what is missing
#   doctor.sh --install --yes   run it (never sudo, never curl|sh)
#   doctor.sh --extra FILE      add a product's own tool rows (repeatable, or SCHWARZWALD_PINS_EXTRA)
#
# The tool list is doctor-tools.table next to this script. SCHWARZWALD_DOCTOR_TABLE overrides it.
# A tool whose --version differs from the table's pin warns: local lint and CI would disagree.
set -u
export GIT_PAGER=cat PAGER=cat # a pager on a terminal blocks a tool nobody is watching
src=${BASH_SOURCE[0]}
[ "${src#*/}" != "$src" ] || src=./$src
here=$(cd "${src%/*}" && pwd -P)
table=${SCHWARZWALD_DOCTOR_TABLE:-$here/doctor-tools.table}
install=0 yes=0 extras=()
if [ -n "${SCHWARZWALD_PINS_EXTRA:-}" ]; then IFS=: read -ra extras <<<"$SCHWARZWALD_PINS_EXTRA"; fi
while [ $# -gt 0 ]; do
  case $1 in
  --install) install=1 ;;
  --yes) yes=1 ;;
  --extra)
    [ $# -ge 2 ] || {
      echo "usage: doctor.sh --extra FILE" >&2
      exit 2
    }
    extras+=("$2")
    shift
    ;;
  *)
    echo "usage: doctor.sh [--install [--yes]] [--extra FILE]" >&2
    exit 2
    ;;
  esac
  shift
done
rc=0 pkgs=()
say() { printf '%s %s %s -> %s\n' "$1" "$2" "$3" "$4"; }

# The rows: the table, the mise.toml pins (their one home) and a product's own, merged by pin-table.py.
# When it cannot merge (a repeated row), fall back to the plain files; the pin-table check below reports it.
rows=$(<"$table")
for e in ${extras[@]+"${extras[@]}"}; do rows+=$'\n'$(<"$e"); done
if [ -f "$here/pin-table.py" ] && command -v python3 >/dev/null 2>&1; then
  eargs=()
  for e in ${extras[@]+"${extras[@]}"}; do eargs+=(--extra "$e"); done
  merged=$(python3 "$here/pin-table.py" --table "$table" ${eargs[@]+"${eargs[@]}"} rows 2>/dev/null) && [[ $merged == *$'\n'* ]] && rows=$merged # one line is not a table: a stub python3
fi
# mise_path NAME: where mise installed NAME (a shim or not on PATH), empty when it did not.
mise_path() { command -v mise >/dev/null 2>&1 && mise which "$1" 2>/dev/null; }
while read -r name level pkg pin _; do
  case $name in '' | '#'*) continue ;; esac
  case $level in
  required | better) ;;
  *)
    say missing "$name" "unknown level '$level' in the tool table" "use required or better"
    rc=1
    continue
    ;;
  esac
  mp=""
  [ "${pin:--}" = - ] || mp=$(mise_path "$name")
  if command -v "$name" >/dev/null 2>&1 || [ -n "$mp" ]; then
    case $name in
    git) say ok git "$(git --version 2>&1)" "-" ;;
    bash)
      v=$(bash -c 'echo "${BASH_VERSINFO[0]}"' 2>/dev/null)
      if [ "${v:-0}" -ge 5 ]; then
        say ok bash "major $v on PATH" "-"
      else
        say missing bash "bash on PATH is older than 5" "brew install bash"
        rc=1
        pkgs+=("$pkg")
      fi
      ;;
    *)
      have="" where=$(command -v "$name" 2>/dev/null)
      if [ -n "$where" ] && [[ $("$name" --version 2>&1) =~ [0-9]+(\.[0-9]+)+ ]]; then have=${BASH_REMATCH[0]}; fi
      if [ "$have" != "$pin" ] && [ -n "$mp" ]; then
        mh=""
        [[ $("$mp" --version 2>&1) =~ [0-9]+(\.[0-9]+)+ ]] && mh=${BASH_REMATCH[0]}
        [ "$mh" != "$pin" ] || { have=$mh where=$mp; }
      fi
      if [ "${pin:--}" = - ] || [ "$have" = "$pin" ]; then
        say ok "$name" "$where${have:+ $have}" "-"
      else say warn "$name" "version ${have:-unknown} on PATH, CI pins $pin" "install $pkg $pin"; fi
      ;;
    esac
  elif [ "$level" = required ]; then
    say missing "$name" "required, not on PATH" "brew install $pkg"
    rc=1
    pkgs+=("$pkg")
  else
    say warn "$name" "better tool, not on PATH" "brew install $pkg"
    pkgs+=("$pkg")
  fi
done <<<"$rows"

# One pin has one home: a product table that repeats a kit row, or a malformed row, is a finding.
if [ -f "$here/pin-table.py" ] && command -v python3 >/dev/null 2>&1; then
  eargs=()
  for e in ${extras[@]+"${extras[@]}"}; do eargs+=(--extra "$e"); done
  if err=$(python3 "$here/pin-table.py" --table "$table" ${eargs[@]+"${eargs[@]}"} list 2>&1 >/dev/null); then
    say ok pin-table "rows parse, no product row repeats a kit row" "-"
  else
    say missing pin-table "$err" "fix the table row named"
    rc=1
  fi
fi

# Kit health: a copy checks itself against its manifest, a checkout checks the products' copies.
root=$(cd "$here/../.." 2>/dev/null && pwd -P)
if [ -f "$here/../check.py" ] || [ -f "$here/check.py" ]; then
  chk=$here/../check.py
  [ -f "$chk" ] || chk=$here/check.py
  if python3 "$chk" >/dev/null 2>&1; then
    say ok kit-copy "matches its manifest" "-"
  else
    say missing kit-copy "differs from its manifest" "make deploy in schwarzwald"
    rc=1
  fi
elif [ -f "$root/sync.py" ] && [ -f "$root/projects.txt" ]; then
  if (cd "$root" && grep -v '^#' projects.txt | while read -r p args; do
    [ -n "$p" ] || continue
    read -ra extra <<<"$args"
    python3 sync.py --check "$p" ${extra[@]+"${extra[@]}"} || exit 1
  done) >/dev/null 2>&1; then
    say ok kit-sync "products match the source" "-"
  else
    say missing kit-sync "a product copy differs" "make deploy-check, then make deploy"
    rc=1
  fi
else
  say warn kit-sync "no kit copy or checkout found from here" "-"
fi
cfg=""
for c in "$here/../guards/config.sh" "$here/../guards/engine.sh"; do [ -f "$c" ] && {
  cfg=$c
  break
}; done
if [ -n "$cfg" ]; then
  if bash -n "$cfg" >/dev/null 2>&1; then
    say ok guards-config "$cfg parses" "-"
  else
    say missing guards-config "$cfg does not parse" "fix the guards config"
    rc=1
  fi
else
  say warn guards-config "no guards config found" "-"
fi

if [ "$install" = 1 ]; then
  if [ "${#pkgs[@]}" -eq 0 ]; then
    echo "install: nothing missing"
    exit "$rc"
  fi
  line="brew install ${pkgs[*]}"
  echo "install: $line"
  if [ "$yes" = 1 ]; then
    command -v brew >/dev/null 2>&1 || {
      echo "install: brew not found" >&2
      exit 1
    }
    brew install "${pkgs[@]}" || exit 1
  else echo "install: dry run, add --yes to run it"; fi
fi
exit "$rc"
