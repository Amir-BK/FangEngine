#!/bin/bash
# Checks full screen in the Windows exe: the launcher, a game and a shared world start in full screen when they were left so, Alt+Enter and F11
# switch it, and the settings file keeps what was switched. The windows are on desktops of their own that are never on the screen; all four at once.
# Prints PASS or FAIL per case and overall.
# Usage (Git Bash): bash tools/check-win-full.sh [EXE]     EXE: build/worldvk.exe (default); first: bash tools/wsl.sh tools/build-vk-win.sh
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
exe=$(cygpath -wa "${1:-build/worldvk.exe}")
D=build/full-check
rm -rf "$D"
pids=""
for c in launcher windowed game online; do
    mkdir -p "$D/$c"
    timeout 90 powershell -NoProfile -ExecutionPolicy Bypass -File tools/check-win-full.ps1 "$exe" "$(cygpath -wa "$D/$c")" "$c" > "$D/$c.log" 2>&1 &
    pids="$pids $!"
done
rc=0
for p in $pids; do wait $p || rc=1; done
cat "$D"/*.log
[ $rc = 0 ] && echo "PASS win-full" || echo "FAIL win-full"
exit $rc
