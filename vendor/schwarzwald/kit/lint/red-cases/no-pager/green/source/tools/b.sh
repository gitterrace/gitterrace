#!/usr/bin/env bash
set -eu
export GIT_PAGER=cat PAGER=cat
git --no-pager diff HEAD~1
