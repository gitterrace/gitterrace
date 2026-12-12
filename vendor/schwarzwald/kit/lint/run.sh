#!/usr/bin/env bash
# Every external linter and every shared lint, one PASS or FAIL line each. A missing tool is a
# FAIL with its install line, never a skip. Run from the product's gate (`make lint`).
#
#   bash <this part>/run.sh [--repo DIR]
#
# The linters read their own config at the repository root (_typos.toml, .vale.ini,
# .gitleaks.toml, .markdownlint-cli2.jsonc, ruff.toml), and only run when that config or the
# files they lint exist. Product values come from schwarzwald/config/lint.toml [run]:
# steps (extra "name|tool|install hint|command" checks), shell_exclude, shellcheck_exclude,
# markdownlint (the pinned markdownlint-cli2), shfmt_args. The part is found from this
# file's own location, so the copy in a product runs the copy beside it.
set -euo pipefail

part="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
repo=""
while (($#)); do
  case $1 in
  --repo)
    repo=${2:?--repo needs a directory}
    shift 2
    ;;
  *)
    echo "run.sh: unknown argument $1" >&2
    exit 2
    ;;
  esac
done
cd "${repo:-$(git rev-parse --show-toplevel)}"

# The shared lints and drift.py need tomllib: the newest python 3.11 or newer on PATH.
# shellcheck source=lib/pick-python.sh
. "${part}/lint/lib/pick-python.sh"
pick_py || {
  echo "FAIL lint: no python 3.11 or newer on PATH (install python3.13)"
  exit 1
}
py=${PY}
# shellcheck source=lib/pinned.sh
. "${part}/lint/lib/pinned.sh"

# [run] settings as lines "key<TAB>value" (lists joined by the unit separator), through tomllib.
cfg=$(
  "${py}" - "${part}/lint/lib" <<'P'
import sys
from pathlib import Path
try:
    import tomllib
except ImportError:
    sys.exit("run.sh: python 3.11 or newer is needed for tomllib")
sys.path.insert(0, sys.argv[1])
import config
# config.load: the defaults, the shfmt_args check and the pins mise.toml holds (drift fails).
d = dict(config.load(Path("."))["run"])
d["kit_copies"] = config.KIT_COPIES
for k, v in d.items():
    print(k + "\t" + ("\x1f".join(map(str, v)) if isinstance(v, list) else str(v)))
P
)
get() { printf '%s\n' "${cfg}" | awk -F'\t' -v k="$1" '$1 == k { print $2 }'; }
IFS=$'\x1f' read -r -a steps <<<"$(get steps)"
IFS=$'\x1f' read -r -a shell_exclude <<<"$(get shell_exclude)"
IFS=$'\x1f' read -r -a kit_copies <<<"$(get kit_copies)"
read -r -a shfmt_args <<<"$(get shfmt_args)"
sc_exclude=$(get shellcheck_exclude)
sc_exclude=${sc_exclude//$'\x1f'/,}
mdl=$(get markdownlint)
# npx --yes installs any npm spec (a URL, npm:other) with no prompt: only a version runs.
if [[ -n ${mdl} && ! ${mdl} =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "FAIL markdownlint: [run] markdownlint must be a version like 0.18.1, not ${mdl}"
  exit 1
fi

fails=0
# run NAME TOOL INSTALL CMD...: run CMD when TOOL exists, report the verdict.
run() {
  local name=$1 tool=$2 install=$3 out
  shift 3
  if [[ " ${PINNED_TOOLS} " != *" ${tool} "* ]]; then
    if ! command -v "${tool}" >/dev/null 2>&1; then
      echo "FAIL ${name}: ${tool} is not installed (${install})"
      fails=$((fails + 1))
      return
    fi
  else
    # The repo's mise.toml pin, never PATH's version (lint/lib/pinned.sh). Its binary replaces
    # the tool's name wherever the command names it.
    local bin a cmd=()
    if ! bin=$(pinned_tool "${tool}" "${PWD}" 2>&1); then
      echo "FAIL ${name}: ${bin} (${install})"
      fails=$((fails + 1))
      return
    fi
    for a in "$@"; do if [[ ${a} == "${tool}" ]]; then cmd+=("${bin}"); else cmd+=("${a}"); fi; done
    set -- "${cmd[@]}"
    tool_bin=${bin} # for a function step (vale_run) that calls the tool itself
  fi
  if out=$("$@" 2>&1); then
    echo "PASS ${name}"
  else
    printf '%s\n' "${out}"
    echo "FAIL ${name}"
    fails=$((fails + 1))
  fi
}

# Tracked shell scripts, minus the [run] shell_exclude pathspecs (the synced copy carries its
# own checks, so a product lists it there).
sh_files() {
  local spec=()
  local e
  for e in ${shell_exclude[@]+"${shell_exclude[@]}"}; do [[ -n ${e} ]] && spec+=(":!:${e}"); done
  git ls-files -z -- '*.sh' ${spec[@]+"${spec[@]}"} | xargs -0 "$@"
}
# The same minus the kit copy: the kit's own gate formats its shell, at the kit's indent.
sh_files_own() {
  local e
  local saved=(${shell_exclude[@]+"${shell_exclude[@]}"})
  for e in ${kit_copies[@]+"${kit_copies[@]}"}; do shell_exclude+=("${e}"); done
  sh_files "$@"
  shell_exclude=(${saved[@]+"${saved[@]}"})
}
# Vale needs its packages in styles/ (git-ignored), fetched once.
vale_run() {
  [[ -d styles ]] && [[ -z $(find styles -mindepth 1 -maxdepth 1 -type d ! -name config 2>/dev/null | head -1) ]] && { "${tool_bin}" sync >/dev/null || return 1; }
  git ls-files -z -- '*.md' | xargs -0 "${tool_bin}" --minAlertLevel=error
}

# A check that cannot run says so. A missing config is a FAIL where every product needs the
# check (typos, gitleaks, ruff on python), else a SKIP, which CI=true turns into a FAIL.
noconf() {
  echo "FAIL $1: no config ($2), so it would not run"
  fails=$((fails + 1))
}
skip() {
  if [[ ${CI:-} == true ]]; then
    echo "FAIL $1: $2 (a skip fails under CI)"
    fails=$((fails + 1))
  else echo "SKIP $1: $2"; fi
}
has_md=$(git ls-files -- '*.md' | head -1)
if [[ -f _typos.toml || -f .typos.toml ]]; then run typos typos "mise install typos" typos; else noconf typos _typos.toml; fi
if [[ -f .vale.ini ]]; then
  run vale vale "mise install vale" vale_run
elif [[ -n ${has_md} ]]; then skip vale "markdown is tracked but .vale.ini is missing"; fi
if [[ -f .gitleaks.toml ]]; then
  run gitleaks gitleaks "mise install gitleaks" gitleaks detect --no-banner -c .gitleaks.toml
else noconf gitleaks .gitleaks.toml; fi
md_files() { git ls-files -z -- '*.md' | xargs -0 -I{} printf './%s\0' {} | xargs -0 "$@"; }
if [[ -n ${mdl} && -n ${has_md} ]]; then
  run markdownlint npx "install node, then npx fetches markdownlint-cli2" md_files npx --yes "markdownlint-cli2@${mdl}" --
elif [[ -n ${has_md} ]]; then skip markdownlint "markdown is tracked but [run] markdownlint pins no version"; fi
if [[ -n $(git ls-files -- '*.sh' | head -1) ]]; then
  run shellcheck shellcheck "mise install shellcheck" sh_files shellcheck -o all -e "${sc_exclude}"
  run shfmt shfmt "mise install shfmt" sh_files_own shfmt -d ${shfmt_args[@]+"${shfmt_args[@]}"}
fi
if [[ -n $(git ls-files -- '*.py' | head -1) ]]; then
  if [[ -f ruff.toml || -f .ruff.toml || -f pyproject.toml ]]; then
    run ruff-check ruff "mise install ruff" ruff check .
    run ruff-format ruff "mise install ruff" ruff format --check .
  else noconf ruff ruff.toml; fi
fi
[[ -d .github/workflows ]] && run actionlint actionlint "mise install actionlint" actionlint

# Drift: the tool configs keep to the shared bases.
[[ -f ${part}/configs/drift.py ]] && run drift "${py}" "install python 3.11" "${py}" "${part}/configs/drift.py" --repo .

# The shared lints, each proved on its red case by red.py.
lint="${part}/lint"
for rule in internal-refs personal-data denylist-parked own-shas actions-pin no-fail-fast dash-standins make-targets make-help make-deps file-length script-orphans root-entries gitignore-base hooks-wiring docs-a11y shortcut-switch changelog commit-dates predictable-temp dist-trust no-pager; do
  [[ -f ${lint}/${rule}.py ]] && run "${rule}" "${py}" "install python 3.11" "${py}" "${lint}/${rule}.py" --repo .
done
[[ -f ${lint}/red.py ]] && run lint-red "${py}" "install python 3.11" "${py}" "${lint}/red.py" --repo .
[[ -f ${lint}/hooks-wiring_test.sh ]] && run hooks-wiring-test bash "install bash" bash "${lint}/hooks-wiring_test.sh"
[[ -f ${lint}/run_test.sh ]] && run run-drift-step bash "install bash" bash "${lint}/run_test.sh"
[[ -f ${part}/hooks/commit-msg_test.sh ]] && run commit-msg-hook bash "install bash" bash "${part}/hooks/commit-msg_test.sh"
for t in stale-index commit-dates reference-transaction; do
  [[ -f ${part}/hooks/${t}_test.sh ]] && run "${t}-hook" bash "install bash" bash "${part}/hooks/${t}_test.sh"
done
[[ -f ${part}/guards/tests/suite.sh ]] && run guards bash "install bash" bash "${part}/guards/tests/suite.sh"

# Product steps: "name|tool|install hint|command". A step's command sees PY, the python 3.11 or
# newer this runner picked, so `$PY scripts/x.py` never falls back to an older plain python3.
export PY=${py}
for s in ${steps[@]+"${steps[@]}"}; do
  [[ -n ${s} ]] || continue
  IFS='|' read -r name tool hint cmd <<<"${s}"
  run "${name}" "${tool}" "${hint}" bash -c "${cmd}"
done

[[ ${fails} -eq 0 ]] || {
  echo "lint: ${fails} failed"
  exit 1
}
echo "lint: all passed"
