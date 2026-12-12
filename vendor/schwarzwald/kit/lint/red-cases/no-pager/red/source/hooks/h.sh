#!/usr/bin/env bash
set -eu
GIT=git
"$GIT" -C "$1" log -1
