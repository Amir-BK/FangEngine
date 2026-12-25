#!/bin/bash
# Waits while a timed comparison has the machine to itself (tools/quiet-timing.sh); tools/wsl.sh runs it before every build, proof and check.
# Usage (Linux): bash tools/quiet-gate.sh     at most 8 minutes; a mark older than 12 minutes was left by a run that died, and does not count
[ "$1" = "--help" ] && { sed -n '2,3p' "$0"; exit 0; }
n=0
while [ $n -lt 480 ] && [ -n "$(find /tmp/fang-quiet -mmin -12 2>/dev/null)" ]; do
  [ $n != 0 ] || echo "waiting: a timed comparison has the machine to itself (a few minutes; tools/quiet-timing.sh)" >&2
  sleep 3; n=$((n + 3))
done
exit 0
