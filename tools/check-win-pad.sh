#!/bin/bash
# Checks that the Windows program reads a gamepad through XInput, with no pad and no window on the desktop: build/worldvk.exe runs
# hidden beside a stand-in xinput1_4.dll (tools/fixtures/fakepad), whose pad holds the left stick ahead and the right one to the right
# and taps A: in the world and in the launcher. Also: a hidden run leaves a pad alone unless FANG_PAD=1 (so no pad on the desk changes
# a picture), and it runs with the system's own DLL.
# Usage (Git Bash): bash tools/check-win-pad.sh     about 15 s; first: bash tools/wsl.sh tools/build-vk-win.sh
[ "$1" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
D=build/fakepad
mkdir -p $D
cat > $D/build.sh <<'S'
cd "$(dirname "$0")/../.."
rustc --edition 2021 -O --target x86_64-pc-windows-gnu -C linker=x86_64-w64-mingw32-gcc --crate-type cdylib --crate-name xinput1_4 -o build/fakepad/xinput1_4.dll tools/fixtures/fakepad/lib.rs
S
bash tools/wsl.sh $D/build.sh || { echo "FAIL win-pad: the stand-in DLL does not build"; exit 1; }
cp build/worldvk.exe $D/worldvk.exe || exit 1
rc=0
# NAME PROGRAM FANG_PAD: runs 120 frames and leaves the summary's input line in $line
run() {
    out=$(FANG_PLAIN=1 FANG_PAD=$3 FANG_VK_HEADLESS=1 FANG_VK_FRAMES=120 FANG_VK_SOUND=0 timeout 60 $2 --window 2>&1); code=$?
    line=$(echo "$out" | grep -aoE 'input:.*' | tail -1)
    [ $code = 0 ] || { echo "FAIL win-pad $1: exit $code"; echo "$out" | tail -5; rc=1; }
}
say() { if [ "$1" = 0 ]; then echo "PASS win-pad $2"; else echo "FAIL win-pad $2 ($line)"; rc=1; fi; }
run stand-in $D/worldvk.exe 1
echo "$line"
keys=$(echo "$line" | sed -nE 's/.*keys seen 0x([0-9a-f]+) .*/\1/p')
dx=$(echo "$line" | sed -nE 's/.*travel dx ([-0-9]+) .*/\1/p')
[ $((0x${keys:-0} & 0x24)) = $((0x24)) ] && [ "${dx:-0}" -gt 100 ]; say $? "the stand-in pad walks, runs and turns"
run hidden $D/worldvk.exe ""
echo "$line" | grep -q 'keys seen 0x0 .* dx 0 dy 0 '; say $? "a hidden run leaves the pad alone"
# up from the launcher's first row is its last, Quit
out=$(FANG_PLAIN=1 FANG_PAD=1 FANG_VK_HEADLESS=1 FANG_MENU_LOG=1 FANG_SETTINGS=$D/settings.txt FANG_VK_FRAMES=600 timeout 60 $D/worldvk.exe --launcher 2>&1)
line=$(echo "$out" | grep -a 'worldvk: menu:' | tr '\n' ';')
echo "$line" | grep -qi 'quit'; say $? "the pad works the launcher"
run system ./build/worldvk.exe 1
[ -n "$line" ]; say $? "it runs with the system's own XInput"
exit $rc
