#!/bin/bash
# Checks the Vulkan launcher, in-game settings menu, settings persistence, and env override precedence headlessly (no visible window).
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-menu.sh [BINARY]     BINARY: build/worldvk-rustc (default) or build/worldvk
#   first: bash tools/wsl.sh tools/build-vk-rustc.sh (or build-vk.sh)
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
set -u
cd "$(dirname "$0")/.."
P=$(pwd)
BIN="$P/${1:-build/worldvk-rustc}"
if [ ! -x "$BIN" ]; then
  echo "error: $BIN not found; build it with bash tools/wsl.sh tools/build-vk-rustc.sh" >&2
  exit 1
fi
D="$P/build/menu-test"
rm -rf "$D"
mkdir -p "$D"
SET="$D/settings.txt"
rc=0

pass() { echo "PASS  $1"; }
fail() { echo "FAIL  $1"; rc=1; }

# Key mask bits (fang::host)
RIGHT=2; LEFT=1; DOWN=8; TAB=33554432; ENTER=64; ESC=32768

# Case 1: Launcher UI navigation, change mode/resolution/volume, toggle VSync in Graphics tab, launch game
# Play tab rows: 0 Mode, 1 Resolution, 2 Display, 3 Volume, 4 Look, 5 Organic, 6 TimePreset, 7 Launch, 8 Quit
# Mode starts Survival -> 3x RIGHT -> Sandbox
# Resolution starts 1280x720 -> 1x RIGHT -> 1600x900
# Volume starts 80 -> 2x LEFT -> 70
# TAB -> Graphics tab: 0 Res, 1 Display, 2 VSync -> 2x DOWN, 1x RIGHT -> VSync OFF
# TAB -> Audio tab, TAB -> Play tab, 7x DOWN -> Launch, ENTER
SCRIPT1="[[2,0],[1,$RIGHT],[1,0],[1,$RIGHT],[1,0],[1,$RIGHT],[1,0],[1,$DOWN],[1,0],[1,$RIGHT],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$LEFT],[1,0],[1,$LEFT],[1,0],[1,$TAB],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$RIGHT],[1,0],[1,$TAB],[1,0],[1,$TAB],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$ENTER],[2,0]]"
FANG_VK_HEADLESS=1 FANG_MENU_LOG=1 FANG_SETTINGS="$SET" FANG_VK_SCRIPT="$SCRIPT1" FANG_VK_FRAMES=60 FANG_VK_CAPTURE="$D/launcher.ppm" \
  timeout 60 "$BIN" --launcher > "$D/case1.log" 2>&1
c1=$?
if [ $c1 -eq 0 ] && grep -q "worldvk: menu: launched" "$D/case1.log"; then
  pass "launcher: scripted navigation and launch exited cleanly"
else
  fail "launcher: launch failed (exit $c1); see $D/case1.log"
  tail -n 10 "$D/case1.log"
fi
if [ -f "$SET" ] && grep -q '^mode=sandbox$' "$SET" && grep -q '^resolution=1600x900$' "$SET" && grep -q '^volume=70$' "$SET" && grep -q '^vsync=0$' "$SET"; then
  pass "launcher: settings persisted to $SET"
else
  fail "launcher: persisted settings mismatch (see $SET)"
  [ -f "$SET" ] && cat "$SET"
fi
if [ -f "$D/launcher.ppm" ] && [ -s "$D/launcher.ppm" ]; then
  pass "launcher: captured launcher frame"
else
  fail "launcher: missing capture $D/launcher.ppm"
fi

# Case 2: Pause menu in --window with FANG_VK_MENU=1 loads saved settings, ESC opens menu (does not quit), adjusts volume & saves
# Pause Menu tab rows: 0 Resume, 1 Res, 2 Display, 3 VSync, 4 Volume, 5 Sensitivity, 6 ViewDist, 7 ToLauncher, 8 Quit
SCRIPT2="[[3,0],[1,$ESC],[2,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$LEFT],[1,0],[1,$TAB],[1,0],[1,$TAB],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$ENTER],[2,0],[1,$ESC],[4,0]]"
FANG_VK_HEADLESS=1 FANG_VK_MENU=1 FANG_MENU_LOG=1 FANG_SETTINGS="$SET" FANG_VK_SCRIPT="$SCRIPT2" FANG_VK_FRAMES=60 FANG_VK_CAPTURE="$D/pause.ppm" \
  timeout 60 "$BIN" --window > "$D/case2.log" 2>&1
c2=$?
if [ $c2 -eq 0 ] && grep -q "session open .* vol=70 " "$D/case2.log" && grep -q "open (esc)" "$D/case2.log" && grep -q "resume (esc)" "$D/case2.log" && grep -q "saved " "$D/case2.log"; then
  pass "pause: loaded saved settings, opened/saved/resumed with ESC"
else
  fail "pause: failed (exit $c2); see $D/case2.log"
  grep "worldvk: menu:" "$D/case2.log" || tail -n 10 "$D/case2.log"
fi
if grep -q '^volume=65$' "$SET"; then
  pass "pause: updated volume=65 persisted"
else
  fail "pause: expected volume=65 in $SET"
  [ -f "$SET" ] && grep '^volume=' "$SET"
fi

# Case 3: Env override precedence over saved settings file
FANG_VK_HEADLESS=1 FANG_VK_MENU=1 FANG_MENU_LOG=1 FANG_SETTINGS="$SET" FANG_VK_VSYNC=1 FANG_SOUND_VOLUME=0.5 FANG_VK_FRAMES=5 \
  timeout 60 "$BIN" --window > "$D/case3.log" 2>&1
c3=$?
if [ $c3 -eq 0 ] && grep -q "session open .* vsync=1 .* vol=50 " "$D/case3.log"; then
  pass "env-override: FANG_VK_VSYNC=1 and FANG_SOUND_VOLUME=0.5 override saved file"
else
  fail "env-override: failed (exit $c3); see $D/case3.log"
  grep "worldvk: menu:" "$D/case3.log" || tail -n 10 "$D/case3.log"
fi

# Case 4: from a session back to the launcher (row 7 of the pause menu), and out of it with ESC: the script starts again on each screen
SCRIPT4="[[3,0],[1,$ESC],[2,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$ENTER],[2,0]]"
FANG_VK_HEADLESS=1 FANG_VK_MENU=1 FANG_MENU_LOG=1 FANG_SETTINGS="$SET" FANG_VK_SCRIPT="$SCRIPT4" FANG_VK_FRAMES=60 \
  timeout 60 "$BIN" --window > "$D/case4.log" 2>&1
c4=$?
if [ $c4 -eq 0 ] && grep -q "return to launcher" "$D/case4.log" && grep -q "launcher open" "$D/case4.log" && grep -q "quit (esc)" "$D/case4.log"; then
  pass "return: session, launcher, quit"
else
  fail "return: failed (exit $c4); see $D/case4.log"
  grep "worldvk: menu:" "$D/case4.log" || tail -n 10 "$D/case4.log"
fi

exit $rc
