#!/usr/bin/env bash
#
# Scratch writes: a session with no scratch dir in mind leaves litter in two places. Inside a
# checkout it is `.scratch-*`, `.wt-scratch` and root files named scratch*, tmp, tmp.*, tmp-*,
# tmp_* or .tmp* (the product .gitignore hides the first two, see lint/gitignore-base.txt, which
# makes the litter invisible instead of gone). Outside it is /tmp, /private/tmp, /var/tmp and $TMPDIR (as the variable or its value). A
# write to any of them is refused and pointed at the scratch dir. The write forms seen: the
# write, edit and multiedit tools, and in a shell command a redirect (>, >>, 2>, &>), tee,
# touch and mkdir (every operand), and cp, mv and install (the destination: the last operand,
# or the -t directory). The session scratch dir (GUARD_SCRATCH_DIR) and the scratch roots
# (GUARD_SCRATCH_ROOTS, the engine's default and the product's config) stay allowed, even when
# one sits under /tmp. A rule reads GUARD_* only: the adapter maps the harness's own scratch dir. `.runs` is a legitimate run folder and stays allowed.
# Writes by tools outside the editor and shell (a build script) are not seen.

_scratch_ok() {
    local path="$1" dir
    # shellcheck disable=SC2086 # GUARD_SCRATCH_ROOTS is a space separated list of literal paths
    for dir in "${GUARD_SCRATCH_DIR:-}" ${GUARD_SCRATCH_ROOTS:-}; do
        [ -n "$dir" ] || continue
        case "$path" in "$dir"/* | "$dir") return 0 ;; esac
    done
    return 1
}

_scratch_bad_path() {
    local path="$1" top="${GUARD_REPO:-}"
    _scratch_ok "$path" && return 1
    case "$path" in
        */.scratch-* | */.wt-scratch | */.wt-scratch/* | /tmp/* | /private/tmp/* | /var/tmp/*) return 0 ;;
    esac
    # $TMPDIR is the per-user temp dir (on macOS under /var/folders): the same litter as /tmp.
    case "${GUARD_TMPDIR:-}" in "" | / ) ;; *) case "$path" in "${GUARD_TMPDIR%/}"/*) return 0 ;; esac ;; esac
    if [ -n "$top" ]; then
        case "$path" in "$top"/*) _scratch_root_name "$(_scratch_first "${path#"$top"/}")" && return 0 ;; esac
    fi
    return 1
}

_scratch_first() { printf '%s' "${1%%/*}"; }

# A root file named like scratch litter: scratch*, tmp, tmp.*, tmp-*, tmp_*, .tmp*. Not tmpl/.
_scratch_root_name() {
    case "$1" in scratch* | tmp | tmp.* | tmp-* | tmp_* | .tmp*) return 0 ;; esac
    return 1
}

# One written operand of a shell command: `bad` when it is litter. Relative names are root names.
_scratch_bad_operand() {
    local t="$1"
    t="${t//\$\{HOME\}/$HOME}"
    t="${t//\$HOME/$HOME}"
    t="${t//\$\{TMPDIR\}/${GUARD_TMPDIR:-/tmp}}"
    t="${t//\$TMPDIR/${GUARD_TMPDIR:-/tmp}}"
    # A quoted ~ in a case pattern is the literal character: the command text is not yet expanded.
    # shellcheck disable=SC2088
    case "$t" in "~") t="$HOME" ;; "~/"*) t="$HOME/${t#\~/}" ;; esac
    case "$t" in
        /*) _scratch_bad_path "$t" ;;
        *) _scratch_bad_path "./$t" && return 0
           _scratch_root_name "$(_scratch_first "${t#./}")" ;;
    esac
}

# A cheap prefilter: does the text name tmp, scratch, $TMPDIR or the value of TMPDIR?
_scratch_mentions() {
    case "$1" in *tmp* | *TMPDIR* | *scratch*) return 0 ;; esac
    case "${GUARD_TMPDIR:-}" in "" | /) return 1 ;; esac
    case "$1" in *"${GUARD_TMPDIR%/}"*) return 0 ;; esac
    return 1
}

# The written operands of the head, one per line: redirect targets, then per command segment the
# operands its write verb names. Quotes are dropped; a command prefix (sudo, env, VAR=x) is skipped.
_scratch_written() {
    local seg word verb i n skip dest mode prev
    local -a w
    _scratch_mentions "$1" || return 0 # every litter path names one of them
    while IFS= read -r seg; do
        _scratch_mentions "$seg" || continue
        read -ra w <<<"$(printf '%s' "$seg" | tr -d "'\"")"
        n=${#w[@]}
        verb="" dest="" mode="" prev=""
        for ((i = 0; i < n; i++)); do
            word="${w[i]}"
            if [ "$mode" = redir ]; then
                printf '%s\n' "$word"
                mode=""
                continue
            fi
            case "$word" in
                [0-9]">"* | "&>"* | ">"*)
                    word="${word#[0-9]}"
                    word="${word#&}"
                    word="${word#>}"
                    word="${word#>}"
                    word="${word#|}"
                    case "$word" in "&"* | "") [ -n "$word" ] || mode=redir ;; *) printf '%s\n' "$word" ;; esac
                    continue
                    ;;
            esac
            if [ -z "$verb" ]; then
                case "$word" in
                    sudo | env | command | nice | exec | time | *=*) continue ;;
                    */tee | tee | */touch | touch | */mkdir | mkdir) verb=all ;;
                    */cp | cp | */mv | mv | */install | install) verb=last ;;
                    *) verb=none ;;
                esac
                continue
            fi
            case "$verb" in
                none) ;;
                *)
                    if [ -n "$prev" ]; then
                        [ "$prev" = t ] && dest="$word"
                        prev=""
                        continue
                    fi
                    case "$word" in
                        -t) prev=t ;;
                        --target-directory=*) dest="${word#*=}" ;;
                        -*) ;;
                        *) if [ "$verb" = all ]; then printf '%s\n' "$word"; else skip="$word"; fi ;;
                    esac
                    ;;
            esac
        done
        [ "$verb" = last ] && [ -n "${dest:-}" ] && printf '%s\n' "$dest"
        [ "$verb" = last ] && [ -z "${dest:-}" ] && [ -n "${skip:-}" ] && printf '%s\n' "$skip"
        skip=""
    done < <(printf '%s\n' "$1" | tr ';&|' '\n' | sed 's/\([0-9]*>>*\)/ \1/g')
}

_scratch_remedy() {
    guard_block \
        "$1 is scratch litter in a checkout: it is git-ignored, so nobody sees it grow." \
        "Write scratch to ${GUARD_SCRATCH_DIR:-the agent scratch dir}, outside the repository."
}

guard_register scratch_names
guard_rule_scratch_names() {
    case "$GUARD_TOOL" in
        write | edit | multiedit)
            _scratch_bad_path "$GUARD_FILE" && _scratch_remedy "$GUARD_FILE"
            ;;
        bash)
            local head target
            head="$(guard_cmd_head)"
            while IFS= read -r target; do
                [ -n "$target" ] || continue
                _scratch_bad_operand "$target" && { _scratch_remedy "$target"; return 0; }
            done < <(_scratch_written "$head")
            ;;
    esac
    return 0
}
