#!/usr/bin/env bash
#
# Better tools: when an agent invokes an old tool and a better one is installed on this machine,
# say which. Advise only: a script or a machine without the better tool keeps working, and nothing
# is refused for being plain POSIX.
#
# The table is DATA, one "old better hint" line each (a product's GUARD_BETTER_TOOLS replaces it).
# A better tool that is not on PATH stays silent, so the advice never names something that does not
# run here. Matched in command position only (guard_cmd_is): prose that mentions grep does not
# fire, and a pipeline stage (`... | grep x`) does, since that is still a grep the agent chose.

GUARD_BETTER_TOOLS_DEFAULT='grep rg rg -n <pattern> <path>: faster, respects .gitignore, recursive by default
egrep rg rg -n <pattern> <path>
fgrep rg rg -nF <literal> <path>
find fd fd <pattern> <dir>: shorter, respects .gitignore
du dust dust <dir>'

guard_register better_tools
guard_rule_better_tools() {
    [ "${GUARD_EVENT:-pre_tool}" = pre_tool ] || return 0
    [ "$GUARD_TOOL" = bash ] || return 0
    local old better hint table="${GUARD_BETTER_TOOLS:-$GUARD_BETTER_TOOLS_DEFAULT}"
    while read -r old better hint; do
        [ -n "$old" ] || continue
        guard_cmd_is "$old([[:space:]]|$)" || continue
        command -v "$better" >/dev/null 2>&1 || continue
        guard_advise "Tip: $better is installed here and does what $old does." "$hint"
        return 0
    done <<<"$table"
    return 0
}
