#!/bin/bash
# Checks that the native Windows window keeps drawing while Windows is in its move, size or menu loop: runs build/worldvk.exe with
# FANG_PLAIN=1 FANG_VK_WINTEST=1, which drives the never-shown window (on a desktop of its own) into each real modal loop with posted messages,
# counts the frames inside, resizes to and from no client area, and closes inside a loop; first that Alt+Enter and F11 ask for full screen. It uses the mouse forms of move and size
# (the keyboard forms move the real cursor); measured with them: the cursor and the foreground window stay as they were.
# Prints PASS or FAIL per case and overall; a hang is a FAIL.
# Usage (Git Bash): bash tools/check-win-window.sh     first: bash tools/wsl.sh tools/build-vk-win.sh
[ "$1" = "--help" ] && { sed -n '2,7p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
out=$(FANG_PLAIN=1 FANG_VK_WINTEST=1 FANG_VK_HEADLESS=1 FANG_VK_SECONDS=60 timeout 90 ./build/worldvk.exe --window 2>&1)
rc=$?
echo "$out" | grep -E '^wintest|panicked' 
# the frames inside the loops were presented at the new sizes: the swapchain followed
echo "$out" | grep -oE 'swapchain rebuilt [0-9]+ times, now [0-9]+x[0-9]+'
if [ $rc = 0 ] && echo "$out" | grep -qx 'wintest: PASS.\?' && echo "$out" | grep -qE 'swapchain rebuilt [1-9]'; then
    echo "PASS win-window"
else
    echo "FAIL win-window (exit $rc)"; echo "$out" | tail -5; exit 1
fi
