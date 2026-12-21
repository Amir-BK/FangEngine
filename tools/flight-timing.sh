#!/bin/bash
# Times a 50-second autopilot circuit in a hidden window on the real GPU with this checkout's build/worldvk-rustc; run it through
# tools/wsl.sh. Usage (Git Bash): bash tools/wsl.sh [SECS=n] tools/flight-timing.sh NAME [NAME=value ...]
#   prints the mean and worst frame time and the stand-in tile lines; the whole log is build/timing-NAME.log.
#   SECS=n seconds of flight (default 50); trailing NAME=value pairs go to the program (FANG_VK_SLOW_MS=8 lists every slow frame).
# Timed flights of all checkouts queue behind one lock (/tmp/fang-timing.lock), so two never overlap; builds and stills of other
# agents still share the machine, so every time here is wall-clock and noisy: compare runs made back to back, twice each, and treat a
# difference under about 15% as noise. Counts (tiles, stand-ins, frames over 8 ms) are steadier than times.
[ "$1" = "--help" ] && { sed -n '2,8p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
n=${1:-run}; shift
exec 9> /tmp/fang-timing.lock
flock 9
BIN=build/worldvk-rustc bash tools/run-worldvk.sh --gpu --headless FANG_RELIEF=1 FANG_VK_FAR=1 FANG_VK_TREES=1 FANG_AUTOPILOT=circuit \
  FANG_FLIGHT_CAM=chase FANG_VK_START=1595953,-212432,280,272,3 FANG_VK_SIZE=1280x720 FANG_VK_VSYNC=0 FANG_VK_MSAA=4 FANG_VK_TIMING=1 \
  FANG_VK_SLOW_MS=50 FANG_VK_STILL_SECONDS=4 FANG_VK_SECONDS=${SECS:-50} "$@" > build/timing-$n.log 2>&1
grep -o "frame time mean[^|]*\|distant [a-z]*: [0-9]* tiles built[^;]*;[^;]*;[^;]*\|far terrain: [0-9]* background[^)]*)" build/timing-$n.log
echo "log: build/timing-$n.log"
