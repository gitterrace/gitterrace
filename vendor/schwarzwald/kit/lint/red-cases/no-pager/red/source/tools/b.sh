#!/usr/bin/env bash
set -eu
export GIT_PAGER=cat PAGER=cat
# the guard is set, but pager.diff in a git config still wins
git diff HEAD~1
