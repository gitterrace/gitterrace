#!/usr/bin/env bash
# run.sh runs configs/drift.py under the newest python 3.11 or newer on PATH. Stubs named like
# every candidate record which one was asked to run drift.py and pass everything else on. Only
# the part of run.sh before the shared lints runs, on a stub part, so the test stays fast.
#
#   bash lint/run_test.sh
set -u
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "${here}/../tools/test-sandbox.sh"
sandbox_make run-test
sandbox_enter

real=$(command -v python3.15 || command -v python3.14 || command -v python3.13 || command -v python3.12 || command -v python3.11 || command -v python3)
mkdir -p bin schwarzwald/config
for name in python3.15 python3.14 python3.13 python3.12 python3.11; do
  cat >"bin/${name}" <<S
#!/usr/bin/env bash
case "\$*" in
*drift.py*) echo "${name}" >"${SANDBOX}/drift-ran"; exit 0 ;;
esac
exec "${real}" "\$@"
S
  chmod +x "bin/${name}"
done
git config user.email t@example.org
git config user.name t
printf '[run]\nshfmt_args = "-i 4 -ci"\n' >schwarzwald/config/lint.toml
# A stub shfmt records its arguments: [run] shfmt_args reach it, the kit copy does not.
printf '#!/bin/sh\necho "$*" >>"%s/shfmt-args"\n' "${SANDBOX}" >bin/shfmt
chmod +x bin/shfmt
mkdir -p vendor/schwarzwald/kit/tools
echo 'echo ok' >own.sh
echo 'echo ok' >vendor/schwarzwald/kit/tools/k.sh
git add bin schwarzwald own.sh vendor
git commit -qm case
mkdir -p part/lint/lib part/configs
cp "${here}/lib/pick-python.sh" "${here}/lib/config.py" "${here}/lib/pinned.sh" "${here}/lib/pinned.py" part/lint/lib/
: >part/configs/drift.py
awk '/^# The shared lints, each/ { exit } { print }' "${here}/run.sh" >part/lint/run.sh
PATH="${PWD}/bin:${PATH}" bash part/lint/run.sh --repo "${PWD}" >out.txt 2>&1
fail=0
if [[ $(cat "${SANDBOX}/drift-ran" 2>/dev/null) == python3.15 ]] && grep -q '^PASS drift' out.txt; then
  echo "ok   run.sh runs drift.py under the newest python"
else
  echo "FAIL run.sh did not run drift.py under the newest python"
  fail=1
fi
if [[ $(cat "${SANDBOX}/shfmt-args" 2>/dev/null) == "-d -i 4 -ci own.sh" ]]; then
  echo "ok   run.sh gives shfmt [run] shfmt_args and skips the kit copy"
else
  echo "FAIL run.sh shfmt call: $(cat "${SANDBOX}/shfmt-args" 2>/dev/null)"
  fail=1
fi
# A non-string shfmt_args stops run.sh with the reason, as config.load does.
printf '[run]\nshfmt_args = ["-i", "4"]\n' >schwarzwald/config/lint.toml
bad=$(PATH="${PWD}/bin:${PATH}" bash part/lint/run.sh --repo "${PWD}" 2>&1)
rc=$?
if [[ ${rc} != 0 && ${bad} == *"shfmt_args must be a string"* ]]; then
  echo "ok   run.sh refuses a non-string shfmt_args"
else
  echo "FAIL run.sh with a list shfmt_args: rc=${rc} ${bad:0:300}"
  fail=1
fi
# A linter whose config is missing says so: a deleted .gitleaks.toml may not drop the secret scan.
for tool in typos gitleaks; do
  if grep -q "^FAIL ${tool}: no config" out.txt; then echo "ok   a missing ${tool} config is a FAIL"; else
    echo "FAIL a missing ${tool} config left no FAIL line"
    fail=1
  fi
done
[[ ${fail} == 0 ]] || cat out.txt
# A shared lint pointed at a folder that is no git checkout says so in one line, never a
# traceback: every lint that reads the tracked files goes through config.tracked.
nogit=$(mktemp -d "${SANDBOX}/nogit.XXXXXX")
for rule in make-help make-targets file-length; do
  err=$(env -u GIT_DIR -u GIT_WORK_TREE GIT_CEILING_DIRECTORIES="${SANDBOX}" \
    "${real}" "${here}/${rule}.py" --repo "${nogit}" 2>&1)
  rc=$?
  if [[ ${rc} == 1 && ${err} == *"not a git checkout"* && ${err} != *Traceback* ]]; then
    echo "ok   ${rule} outside a checkout exits 1 with one line"
  else
    echo "FAIL ${rule} outside a checkout: rc=${rc} ${err:0:300}"
    fail=1
  fi
done
# Every install hint names the mise pin, never brew: the tools are pinned in mise.toml.
if grep -nE 'brew install' "${here}/run.sh" "${here}/changelog.py"; then
  echo "FAIL an install hint names brew, not mise"
  fail=1
else echo "ok   install hints name mise"; fi
exit "${fail}"
