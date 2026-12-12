# shellcheck shell=bash
# The one way kit shell runs a lint or format tool: the version mise.toml pins, never whatever is
# first on PATH (brew's shfmt 3.15 formats differently from the pinned 3.14.1). Source it, then:
#
#   bin=$(pinned_tool shfmt [ROOT]) || exit 1    # the reason is on stderr
#   pin=$(tool_pin npm:markdownlint-cli2 [ROOT])  # the pinned version, empty when unpinned
#
# ROOT (default: the git top level) holds mise.toml. A tool it pins is taken from `mise which`
# when mise exists, else from PATH, and its --version must name the pin, or the call fails
# saying which binary has which version. A repo with a mise.toml that does not pin the tool fails.
# A repo without mise.toml (a product that pins tools elsewhere) gets PATH's tool unchecked.
# A pin is an exact version: a fuzzy one ("3", "latest", "3.14") names no --version line and
# fails closed, so a pin never floats with the host.
# The same rules in Python: lint/lib/pinned.py.

# The lint and format tools the kit runs pinned. Another tool (npx, python, a product step's
# cargo) is taken from PATH: npx gets its package version as an argument.
PINNED_TOOLS="shfmt shellcheck ruff typos vale gitleaks actionlint taplo git-cliff ast-grep"

_pin_root() { printf '%s\n' "${1:-$(git rev-parse --show-toplevel 2>/dev/null || pwd)}"; }

tool_pin() { # NAME [ROOT]: the version ROOT/mise.toml [tools] pins for NAME
  local f
  f="$(_pin_root "${2:-}")/mise.toml"
  [[ -f ${f} ]] || return 0
  awk -v k="$1" '/^\[/ { on = ($0 == "[tools]"); next }
    on { line = $0; sub(/[ \t]*#.*/, "", line); n = index(line, "=")
      if (!n) next
      key = substr(line, 1, n - 1); gsub(/^[ \t"]+|[ \t"]+$/, "", key)
      val = substr(line, n + 1); gsub(/^[ \t"]+|[ \t"]+$/, "", val)
      if (key == k) { print val; exit } }' "${f}"
}

_tool_version() { # BIN NAME: the first lines the tool prints about its version
  if [[ $2 == gitleaks ]]; then "$1" version 2>&1 | head -3; else "$1" --version 2>&1 | head -3; fi
}

pinned_tool() { # NAME [ROOT]: the path of NAME at its pin, or 1 with the reason on stderr
  local name=$1 root pin bin got
  root=$(_pin_root "${2:-}")
  if [[ ! -f ${root}/mise.toml ]]; then
    command -v "${name}" 2>/dev/null && return 0
    echo "${name} is not installed: mise install ${name}, or your package manager" >&2
    return 1
  fi
  pin=$(tool_pin "${name}" "${root}")
  if [[ -z ${pin} ]]; then
    echo "${name} is not pinned in ${root}/mise.toml [tools]: pin it, PATH's version must not decide" >&2
    return 1
  fi
  bin=""
  if command -v mise >/dev/null 2>&1; then bin=$(cd "${root}" && mise which "${name}" 2>/dev/null); fi
  [[ -n ${bin} ]] || bin=$(command -v "${name}" 2>/dev/null)
  if [[ -z ${bin} ]]; then
    echo "${name} ${pin} is not installed: mise install ${name}" >&2
    return 1
  fi
  got=$(_tool_version "${bin}" "${name}")
  if ! grep -Eq "(^|[^0-9.])${pin//./\\.}([^0-9.]|$)" <<<"${got}"; then
    echo "${name} at ${bin} is ${got%%$'\n'*}, mise.toml pins ${pin}: mise install ${name}, run through mise exec --" >&2
    return 1
  fi
  printf '%s\n' "${bin}"
}
