#!/bin/bash
# Checks the Vulkan launcher, in-game settings menu, settings persistence, env override precedence and what a save writes headlessly (no visible window).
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
RIGHT=2; LEFT=1; UP=4; DOWN=8; TAB=33554432; ENTER=64; ESC=32768

# Case 5: playing with others: the name and the word are typed (one character a frame), kept in a file of their own beside the settings and in no
# line of the log; without a server the game says so and goes on
O5="$D/online"; mkdir -p "$O5"; printf 'mode=online\nresolution=320x200\nfar=0\n' > "$O5/settings.txt"
# rows: 0 Mode, 1 Your Name, 2 Invitation Word, 3 Server, 4 Resolution, 5 Display, 6 Volume, 7 Launch
SCRIPT5="[[3,0],[2,$DOWN],[2,0],[2,$ENTER],[12,0],[1,$DOWN],[1,0],[1,$ENTER],[9,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$ENTER],[2,0]]"
FANG_PLAIN=1 FANG_VK_HEADLESS=1 FANG_MENU_LOG=1 FANG_ONLINE_LOG=1 FANG_SETTINGS="$O5/settings.txt" FANG_VK_SCRIPT="$SCRIPT5" FANG_MENU_TYPE="        bob miller|     sesame|" FANG_VK_FRAMES=60 \
  timeout 60 "$BIN" --launcher > "$D/case5.log" 2>&1 &
online=$!

# Case 1: Launcher UI navigation, change mode/resolution/volume, toggle VSync in Graphics tab, launch game
# Play tab rows: 0 Mode, 1 Resolution, 2 Display, 3 Volume, 4 TimePreset, 5 Launch, 6 Quit
# Mode starts Survival Arcade -> 4x RIGHT (Hardcore, Airlift, Flight) -> Sandbox
# Resolution starts 1280x720 -> 1x RIGHT -> 1600x900
# Volume starts 80 -> 2x LEFT -> 70
# TAB -> Graphics tab: 0 Res, 1 Display, 2 VSync -> 2x DOWN, 1x RIGHT -> VSync OFF
# TAB -> Audio tab, TAB -> Play tab, 5x DOWN -> Launch, ENTER
SCRIPT1="[[2,0],[1,$RIGHT],[1,0],[1,$RIGHT],[1,0],[1,$RIGHT],[1,0],[1,$RIGHT],[1,0],[1,$DOWN],[1,0],[1,$RIGHT],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$LEFT],[1,0],[1,$LEFT],[1,0],[1,$TAB],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$RIGHT],[1,0],[1,$TAB],[1,0],[1,$TAB],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$ENTER],[2,0]]"
FANG_PLAIN=1 FANG_VK_HEADLESS=1 FANG_MENU_LOG=1 FANG_SETTINGS="$SET" FANG_VK_SCRIPT="$SCRIPT1" FANG_VK_FRAMES=60 FANG_VK_CAPTURE="$D/launcher.ppm" \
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
SCRIPT2="[[3,0],[1,$ESC],[2,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$LEFT],[1,0],[1,$TAB],[1,0],[1,$TAB],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$ENTER],[2,0],[1,$ESC],[4,0]]"
FANG_PLAIN=1 FANG_VK_HEADLESS=1 FANG_VK_MENU=1 FANG_MENU_LOG=1 FANG_SETTINGS="$SET" FANG_VK_SCRIPT="$SCRIPT2" FANG_VK_FRAMES=60 FANG_VK_CAPTURE="$D/pause.ppm" \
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
FANG_PLAIN=1 FANG_VK_HEADLESS=1 FANG_VK_MENU=1 FANG_MENU_LOG=1 FANG_SETTINGS="$SET" FANG_VK_VSYNC=1 FANG_SOUND_VOLUME=0.5 FANG_VK_FRAMES=5 \
  timeout 60 "$BIN" --window > "$D/case3.log" 2>&1
c3=$?
if [ $c3 -eq 0 ] && grep -q "session open .* vsync=1 .* vol=50 " "$D/case3.log"; then
  pass "env-override: FANG_VK_VSYNC=1 and FANG_SOUND_VOLUME=0.5 override saved file"
else
  fail "env-override: failed (exit $c3); see $D/case3.log"
  grep "worldvk: menu:" "$D/case3.log" || tail -n 10 "$D/case3.log"
fi

# A script that presses each key in turn (one frame down, one up), after a few frames for the session to start.
keys() {
  local out="[[3,0]" k
  for k in "$@"; do out="$out,[1,$k],[1,0]"; done
  echo "$out,[2,0]]"
}
# Pause menu: DOWN to "Master Volume" on the first tab; TAB twice is Audio & HUD, whose rows 5, 6 and 7 are Ballistics, Save and Reset.
VOL="$DOWN $DOWN $DOWN $DOWN"
AUDIO="$TAB $TAB"
SAVE="$DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $ENTER"
MORE=4096

# A settings file as the launcher writes it: the arguments replace lines of the defaults.
write_settings() {
  local f=$1 kv
  shift
  printf '%s\n' '# FangEngine settings' mode=survival resolution=1280x720 fullscreen=0 vsync=1 msaa=4 sound=1 volume=80 sensitivity=100 \
    view_distance=24 clouds=1 ao=1 bloom=1 grade=1 dash=1 debug_hud=0 time_preset=0 ballistics=mode \
    outfit_top=0 outfit_color=0 outfit_pants=0 outfit_pack=1 outfit_hat=0 outfit_hair=0 outfit_hair_color=0 outfit_skin=0 > "$f"
  for kv in "$@"; do sed -i "s/^${kv%%=*}=.*/$kv/" "$f"; done
}
# The values the window mode does not take from the file, all unlike its own defaults.
OWN="mode=flight view_distance=12 time_preset=2 outfit_hat=1"

# run NAME SCRIPT [VAR=value ...] -- --window|--launcher
run() {
  local name=$1 script=$2
  shift 2
  local envs=()
  case " $* " in *" --window "*) envs=(FANG_PLAIN=1) ;; esac   # (quick: it is drawn by the CPU here)
  while [ "$1" != "--" ]; do envs+=("$1"); shift; done
  env FANG_VK_HEADLESS=1 FANG_VK_MENU=1 FANG_MENU_LOG=1 FANG_SETTINGS="$D/$name.txt" FANG_VK_SCRIPT="$script" FANG_VK_FRAMES=60 "${envs[@]}" \
    timeout 60 "$BIN" "$2" > "$D/$name.log" 2>&1
}
# check NAME WHAT: the file NAME.txt is NAME.want
check() {
  if diff "$D/$1.want" "$D/$1.txt" > "$D/$1.diff"; then
    pass "$2"
  else
    fail "$2; expected < got >, see $D/$1.log"
    cat "$D/$1.diff"
  fi
}
# logged NAME PATTERN WHAT
logged() {
  if grep -q "$2" "$D/$1.log"; then
    pass "$3"
  else
    fail "$3; see $D/$1.log"
    grep "worldvk: menu:" "$D/$1.log" || tail -n 10 "$D/$1.log"
  fi
}

# Case 4: saving from --window keeps what the window mode does not take from the file, and writes what was changed in the menu.
# FANG_VK_MAXVIEW=6 makes the world clamp the view: the program's doing, not the user's.
write_settings "$D/keep.txt" $OWN
write_settings "$D/keep.want" $OWN volume=75
run keep "$(keys $ESC $VOL $LEFT $AUDIO $SAVE)" -- --window
check keep "window save: keeps mode, sound, clouds, view, time and outfit; writes the changed volume"
write_settings "$D/clamp.txt" $OWN
write_settings "$D/clamp.want" $OWN
run clamp "$(keys $ESC $AUDIO $SAVE)" FANG_VK_MAXVIEW=6 -- --window
check clamp "window save: a view distance only clamped by the world is not written"

# Case 5: the view and the debug overlay changed by keys while playing count
write_settings "$D/play.txt" $OWN
write_settings "$D/play.want" $OWN view_distance=9 debug_hud=1
run play "$(keys $MORE $TAB $ESC $AUDIO $SAVE)" -- --window
check play "window save: view distance (+) and debug overlay (Tab) changed while playing are written"

# Case 6: an environment override active during a save is not written
write_settings "$D/env.txt" $OWN
write_settings "$D/env.want" $OWN
run env "$(keys $ESC $AUDIO $SAVE)" FANG_SOUND=0 FANG_SOUND_VOLUME=0.5 FANG_VK_VSYNC=false FANG_VK_LOOK=0 -- --window
check env "env override: not written by a save"
logged env "session open .* vsync=0 .* sound=0 vol=50 " "env override: FANG_VK_VSYNC=false turns vsync off"
write_settings "$D/soundon.txt"
run soundon "$(keys)" FANG_VK_SOUND=true -- --window
logged soundon "session open .* sound=1 " "env override: FANG_VK_SOUND=true turns sound on"

# Case 7: a value the user changes while an override is active is written
write_settings "$D/envchange.txt" $OWN
write_settings "$D/envchange.want" $OWN volume=45
run envchange "$(keys $ESC $VOL $LEFT $AUDIO $SAVE)" FANG_SOUND_VOLUME=0.5 -- --window
check envchange "env override: a value changed in the menu is written"

# Case 8: reset defaults, then save, writes the default of every key
write_settings "$D/reset.txt" $OWN msaa=2 sensitivity=150
write_settings "$D/reset.want"
run reset "$(keys $ESC $AUDIO $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $ENTER $UP $ENTER)" -- --window
check reset "reset defaults then save: writes the defaults"

# Case 9: change, save, change back, save: the last value is in the file. Volume row 1 of the audio tab, Save row 6.
write_settings "$D/back.txt" $OWN
write_settings "$D/back.want" $OWN
run back "$(keys $ESC $AUDIO $DOWN $LEFT $DOWN $DOWN $DOWN $DOWN $DOWN $ENTER $UP $UP $UP $UP $UP $RIGHT $DOWN $DOWN $DOWN $DOWN $DOWN $ENTER)" -- --window
logged back "saved .* vol=75 " "change and save: saved"
check back "change back and save: the final value is written"

# Case 10: from --window, "Return to launcher" shows the launcher's settings (the launcher's ESC then quits)
TO_LAUNCHER="$ESC $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $ENTER"
write_settings "$D/return.txt" $OWN
run return "$(keys $TO_LAUNCHER)" -- --window
logged return "launcher open mode=flight .* sound=1 .* view=12 .* clouds=1 " "window to launcher: shows the launcher's saved settings"
run returnmem "$(keys $TO_LAUNCHER)" FANG_SETTINGS=none -- --window
logged returnmem "launcher open mode=sandbox .* sound=0 " "window to launcher with saving off: keeps the values in memory"

# Case 11: every mode has the whole game, and FANG_CARS, FANG_HOUSES and FANG_RELIEF=0 win in a session started from the launcher. Play tab row 5 is Launch.
LAUNCH="$DOWN $DOWN $DOWN $DOWN $DOWN $ENTER"
write_settings "$D/mode.txt" mode=sandbox
run mode "$(keys $LAUNCH)" -- --launcher
logged mode "session open .* cars=1 houses=1 relief=1" "launcher session, variables unset: all on"
write_settings "$D/off.txt" mode=sandbox
run off "$(keys $LAUNCH)" FANG_CARS=0 FANG_HOUSES=0 FANG_RELIEF=0 -- --launcher
logged off "session open .* cars=0 houses=0 relief=0" "launcher session: FANG_CARS, FANG_HOUSES, FANG_RELIEF=0 turn them off"
write_settings "$D/on.txt" mode=flight
run on "$(keys $LAUNCH)" -- --launcher
logged on "session open .* look=1 .* far=1 .* cars=1 houses=1 relief=1" "launcher session: flight has all of it too"

# Case 11b: survival is two modes: one step to the right of arcade is hardcore, kept under a name of its own; which one a session plays is what was
# picked, whatever FANG_HARDCORE says, and without the launcher that switch decides (three sessions side by side).
# Bullets fly in hardcore only, unless the setting says otherwise, and FANG_BALLISTICS wins over both (two more)
write_settings "$D/hard.txt"
write_settings "$D/hard.want" mode=hardcore
write_settings "$D/arcade.txt"
run hard "$(keys $RIGHT $LAUNCH)" -- --launcher & one=$!
run arcade "$(keys $LAUNCH)" FANG_HARDCORE=1 -- --launcher & two=$!
run hardenv "$(keys)" FANG_SURVIVAL=1 FANG_HARDCORE=1 -- --window & three=$!
write_settings "$D/flies.txt" ballistics=on
run flies "$(keys $LAUNCH)" -- --launcher & four=$!
write_settings "$D/flat.txt" mode=hardcore ballistics=on
run flat "$(keys $LAUNCH)" FANG_BALLISTICS=0 -- --launcher & five=$!
wait $one $two $three $four $five
logged flies "session open mode=survival .* survival=arcade ballistics=1" "launcher session: arcade with Advanced Ballistics on"
logged flat "session open mode=hardcore .* survival=hardcore ballistics=0" "launcher session: FANG_BALLISTICS=0 wins over the mode and the setting"
logged hard "changed Game Mode -> Hardcore Survival" "launcher: hardcore survival is beside arcade"
logged hard "session open mode=hardcore .* survival=hardcore ballistics=1" "launcher session: hardcore, where bullets fly"
check hard "launcher: hardcore is kept"
logged arcade "session open mode=survival .* survival=arcade ballistics=0" "launcher session: a kept mode=survival is arcade, whatever the switch says"
logged hardenv "session open .* survival=hardcore ballistics=1" "window: FANG_HARDCORE=1 is hardcore"

# Case 12: from a session back to the launcher (row 7 of the pause menu), and out of it with ESC: the script starts again on each screen
SCRIPT4="[[3,0],[1,$ESC],[2,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$ENTER],[2,0]]"
FANG_PLAIN=1 FANG_VK_HEADLESS=1 FANG_VK_MENU=1 FANG_MENU_LOG=1 FANG_SETTINGS="$SET" FANG_VK_SCRIPT="$SCRIPT4" FANG_VK_FRAMES=60 \
  timeout 60 "$BIN" --window > "$D/case4.log" 2>&1
c4=$?
if [ $c4 -eq 0 ] && grep -q "return to launcher" "$D/case4.log" && grep -q "launcher open" "$D/case4.log" && grep -q "quit (esc)" "$D/case4.log"; then
  pass "return: session, launcher, quit"
else
  fail "return: failed (exit $c4); see $D/case4.log"
  grep "worldvk: menu:" "$D/case4.log" || tail -n 10 "$D/case4.log"
fi

# Case 5, begun first
wait $online
c5=$?
if [ $c5 -eq 0 ] && grep -q '^name=Bob Miller$' "$O5/fang-online.txt" && grep -q '^word=sesame$' "$O5/fang-online.txt" && ! grep -q "sesame\|Miller" "$O5/settings.txt" "$D/case5.log"; then
  pass "online: name and word typed, kept apart from the settings"
else
  fail "online: typed rows (exit $c5); see $D/case5.log and $O5"
  grep "worldvk:" "$D/case5.log" | cut -c1-200 | tail -n 10
fi
if grep -q "worldvk: online: away who 0 .*could not connect" "$D/case5.log"; then
  pass "online: without a server the game runs and tries again"
else
  fail "online: without a server; see $D/case5.log"
fi

exit $rc
