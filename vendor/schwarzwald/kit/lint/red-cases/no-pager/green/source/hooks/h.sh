#!/usr/bin/env bash
set -eu
GIT=git
"$GIT" -C "$1" --no-pager log -1
printf "git log is not run here\n"
