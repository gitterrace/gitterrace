#!/usr/bin/env bash
# quiet.sh: run a command only when the machine is quiet, one such command at a time.
#
#   quiet.sh [--class NAME] [--max-load N] [--timeout S] [--granted] -- cmd...
#
# --class NAME (apple, sim, full, filtered) names the lock: one lock per class and machine, shared by
# every product, so two gates of one class never overlap and an apple step waits only for apple.
# Takes one machine-wide lock (a per-user 0700 dir under ${XDG_RUNTIME_DIR:-$TMPDIR}, mkdir is the
# atomic step, the holder pid is written inside, a lock whose pid is dead is cleared), then waits
# until the 1-minute load average is below N, runs cmd and releases the lock on any exit. N comes
# from --max-load, else $QUIET_MAX_LOAD, else twice the CPU count: background agents keep a busy
# machine near one load per core, so the CPU count alone would wait forever. Exit code is cmd's,
# or 75 on timeout. Use it for benches, timing tests and
# full gates so lanes do not start them together and read noise.
# --granted (or QUIET_GRANTED=1) is set only by a caller that already holds a granted slot: it keeps
# the class lock but skips the load wait, because the slot's own children (a container, a build) make
# the load and would deadlock the wait. Nothing sets it implicitly: an ungranted caller always waits.
# Trade-off: the grant is trusted, not verified, so a slot script must set it deliberately.
# QUIET_LOAD_CMD (tests only) replaces the load reading: a command printing a number.
set -u
max="${QUIET_MAX_LOAD:-}"
timeout=0
class=""
granted=""
[ "${QUIET_GRANTED:-}" = 1 ] && granted=1
while [ $# -gt 0 ]; do
  case $1 in
  --class)
    class=${2:?--class needs a name}
    shift 2
    ;;
  --max-load)
    max=${2:?--max-load needs a value}
    shift 2
    ;;
  --timeout)
    timeout=${2:?--timeout needs a value}
    shift 2
    ;;
  --granted)
    granted=1
    shift
    ;;
  --)
    shift
    break
    ;;
  *) break ;;
  esac
done
[ $# -gt 0 ] || {
  echo "usage: quiet.sh [--class NAME] [--max-load N] [--timeout S] [--granted] -- cmd..." >&2
  exit 2
}
if [ -z "$max" ]; then
  max=$((2 * $(sysctl -n hw.ncpu 2>/dev/null || nproc 2>/dev/null || echo 1)))
fi
load() {
  if [ -n "${QUIET_LOAD_CMD:-}" ]; then
    sh -c "$QUIET_LOAD_CMD"
    return
  fi
  if [ -r /proc/loadavg ]; then
    cut -d' ' -f1 /proc/loadavg
  else sysctl -n vm.loadavg | tr -d '{}' | awk '{print $1}'; fi
}
base=${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}
dir="${base%/}/quiet-$(id -u)"
mkdir -p "$dir" && chmod 700 "$dir" || exit 1
case $class in *[!A-Za-z0-9_-]*)
  echo "quiet: bad class $class" >&2
  exit 2
  ;;
esac
lock="$dir/lock${class:+-$class}"
start=$SECONDS
holder() { cat "$lock/pid" 2>/dev/null || echo "?"; }
announced=0
while :; do
  if mkdir "$lock" 2>/dev/null; then
    echo $$ >"$lock/pid"
    break
  fi
  p=$(holder)
  if [ "$p" != "?" ] && [ -n "$p" ] && ! kill -0 "$p" 2>/dev/null; then
    rm -rf "$lock"
    continue
  fi
  if [ "$announced" = 0 ]; then
    echo "quiet: waiting, lock held, holder pid $p" >&2
    announced=1
  fi
  if [ "$timeout" -gt 0 ] && [ $((SECONDS - start)) -ge "$timeout" ]; then exit 75; fi
  sleep 1
done
child=""
pg=""
# stop_child sends TERM to the child's whole process group when it has one, else to the child pid.
stop_child() {
  [ -z "$child" ] && return 0
  if [ -n "$pg" ]; then kill -TERM -- "-$child" 2>/dev/null; else kill -TERM "$child" 2>/dev/null; fi
  wait "$child" 2>/dev/null
  return 0
}
# A signal is forwarded (INT as TERM: a background child of a script ignores INT) to the child, then the lock is released by the EXIT trap. Bash defers a trap
# while a foreground command runs, so the child runs in the background and is waited on.
trap 'rm -rf "$lock"' EXIT
trap 'stop_child; exit 143' TERM
trap 'stop_child; exit 130' INT
announced=0
while [ -z "$granted" ]; do
  l=$(load)
  if awk -v l="$l" -v m="$max" 'BEGIN{exit !(l < m)}'; then break; fi
  if [ "$announced" = 0 ]; then
    echo "quiet: waiting, load $l > $max, holder pid $$" >&2
    announced=1
  fi
  if [ "$timeout" -gt 0 ] && [ $((SECONDS - start)) -ge "$timeout" ]; then exit 75; fi
  sleep 1
done
# The grant is for this call only: a nested quiet.sh in the child must wait for its own slot.
unset QUIET_GRANTED
# Bash gives a background job /dev/null stdin; the explicit <&0 keeps the caller's stdin. Trade-off: a foreground child with a trap would defer TERM until it ends, so we keep the background child.
# The child gets its own process group (set -m), so a signal reaches its grandchildren too. Trade-off: a job in
# its own group that reads a terminal is stopped, so a tty stdin keeps the old child-pid-only forwarding.
if [ ! -t 0 ]; then
  set -m
  pg=1
fi
"$@" <&0 &
child=$!
set +m
rc=0
wait "$child" || rc=$?
# A signal during the wait runs its trap, which exits; a plain exit reaches here.
exit "$rc"
