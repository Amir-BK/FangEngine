#!/bin/bash
# Checks the Vulkan launcher, in-game settings menu, settings persistence, env override precedence and what a save writes headlessly (no visible window).
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-menu.sh [BINARY]     BINARY: build/worldvk-rustc (default) or build/worldvk
#   first: bash tools/wsl.sh tools/build-vk-rustc.sh (or build-vk.sh), and bash tools/wsl.sh tools/build-server.sh for the cases with a server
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

# Cases 5: playing with others. The launcher's script and what is typed (one character a frame, from the first) are put together here: k KEY is
# a key pressed, idle N lets frames go by, typed TEXT types into the row that the key just before has opened.
begin() { S="[[3,0]"; T=""; at=3; before=0; }
k() { before=$at; S="$S,[2,$1],[4,0]"; at=$((at + 6)); }
idle() { S="$S,[$1,0]"; at=$((at + $1)); }
typed() {
  while [ ${#T} -le $before ]; do T="$T "; done
  T="$T$1"
  [ ${#T} -lt $at ] || idle $((${#T} - at + 2))
}
# online NAME DIR [VAR=value ...]: the launcher with the script and the text so far
online() {
  local name=$1 dir=$2
  shift 2
  # (FANG_HOME: somebody may have a server running on this machine, which the list would find)
  # (without what is only to be looked at: it is drawn by the CPU here. Not FANG_PLAIN: that is another island than the server's)
  env FANG_HOME= FANG_VK_FAR=0 FANG_VK_LOOK=0 FANG_VK_CLOUDS=0 FANG_VK_HEADLESS=1 FANG_MENU_LOG=1 FANG_ONLINE_LOG=2 FANG_SETTINGS="$dir/settings.txt" FANG_VK_SCRIPT="$S]" FANG_MENU_TYPE="$T" "$@" \
    timeout ${LIMIT:-180} "$BIN" --launcher > "$D/$name.log" 2>&1
}
online_dir() {
  mkdir -p "$1"
  printf 'mode=online\nresolution=320x200\n' > "$1/settings.txt"
}
# rows of the launcher: 0 Mode, 1 Your Name, 2 Resolution, 3 Display, 4 Volume, 5 Choose a server, 6 Quit
# rows of the page of servers: the servers, Password, Join, Add a Server, Back
to_servers() { k $DOWN; k $DOWN; k $DOWN; k $DOWN; k $DOWN; k $ENTER; }

# a server of this checkout, for the cases that need one
PORT=$((20000 + RANDOM % 20000))
server=""
if [ -x "$P/build/worldserver" ]; then
  "$P/build/worldserver" --listen "127.0.0.1:$PORT" --word sesame --title Check --mode hardcore --steps 3600 > "$D/server.log" 2>&1 &
  server=$!
  trap 'kill $server 2>/dev/null' EXIT
  for i in $(seq 100); do grep -q "worldserver: protocol" "$D/server.log" && break; sleep 0.1; done
else
  fail "online: build/worldserver not found; build it with bash tools/wsl.sh tools/build-server.sh"
fi

# Case 5a: the name is typed, the server of fang-servers.txt is found, chosen and its password typed, and the game gets in. Both are kept in a file
# of their own beside the settings, and are in no line of the log. The second server of the list is nobody.
O5="$D/online"; online_dir "$O5"
printf '# servers\nws://127.0.0.1:%s/   # this one\nnot an address\nws://127.0.0.1:1/\n' "$PORT" > "$O5/fang-servers.txt"
begin; k $DOWN; k $ENTER; typed "bob miller|"; k $DOWN; k $DOWN; k $DOWN; k $DOWN; k $ENTER; idle 2000; k $ENTER; typed "sesame|"
online case5 "$O5" FANG_VK_FRAMES=1000000 FANG_VK_SECONDS=20 &
joins=$!

# Case 5b: the page stays open for 25 s, longer than the server keeps a line without a hello: the server is found once and stays found
O5b="$D/stays"; online_dir "$O5b"; cp "$O5/fang-servers.txt" "$O5b/"
begin; to_servers
LIMIT=27 online case5b "$O5b" &
stays=$!

# Case 5c: nobody there: JOIN says so and starts nothing. An address that is none is not added; one that is, is, and is kept
O5c="$D/nobody"; online_dir "$O5c"; printf 'ws://127.0.0.1:1/\n' > "$O5c/fang-servers.txt"
begin; to_servers; idle 1000; k $DOWN; k $DOWN; k $ENTER; k $DOWN; k $ENTER; typed "nonsense|"; k $ENTER
# (the row still holds what was not added: eight backspaces)
typed $'\b\b\b\b\b\b\b\bws://127.0.0.1:2/|'; idle 5; k $ESC; k $ESC
online case5c "$O5c" FANG_VK_FRAMES=1000000
c5c=$?
cp "$O5c/fang-online.txt" "$O5c/added.txt" 2>/dev/null
# 5d: in the next run the added one is the chosen row, and Backspace takes it off the list
begin; to_servers; idle 20; before=$at; typed $'\b'; idle 5; k $ESC; k $ESC
online case5d "$O5c" FANG_VK_FRAMES=1000000
c5d=$?

# Case 5f: a server on this machine that is on no list gets a row of its own when it answers, and can be chosen
O5f="$D/home"; online_dir "$O5f"; printf 'ws://127.0.0.1:1/\n' > "$O5f/fang-servers.txt"
begin; to_servers; idle 1500; k $DOWN; k $ENTER; typed "x|"; idle 5; k $ESC; k $ESC; k $ESC
online case5f "$O5f" FANG_HOME="ws://127.0.0.1:$PORT/" FANG_VK_FRAMES=1000000 &
homes=$!

# Case 5e: without a server, a game that goes straight online runs and tries again
O5e="$D/away"; online_dir "$O5e"
env FANG_VK_FAR=0 FANG_VK_LOOK=0 FANG_VK_CLOUDS=0 FANG_VK_HEADLESS=1 FANG_ONLINE=1 FANG_ONLINE_LOG=1 FANG_SERVER=ws://127.0.0.1:1/ FANG_SETTINGS="$O5e/settings.txt" FANG_VK_FRAMES=60 \
  timeout 180 "$BIN" --window > "$D/case5e.log" 2>&1

# Case 1: Launcher UI navigation, change mode/resolution/volume, toggle VSync in Graphics tab, launch game
# Play tab rows: 0 Mode, 1 Resolution, 2 Display, 3 Volume, 4 TimePreset, 5 Launch, 6 Quit
# Mode starts Survival Arcade -> 4x RIGHT (Hardcore, Airlift, Flight) -> Sandbox
# Resolution starts 1280x720 -> 1x RIGHT -> 1600x900
# Volume starts 80 -> 2x LEFT -> 70
# TAB -> Graphics tab: 0 Res, 1 Display, 2 VSync -> 2x DOWN, 1x RIGHT -> VSync OFF
# TAB -> Audio tab, TAB -> Play tab, 5x DOWN -> Launch, ENTER
SCRIPT1="[[2,0],[1,$RIGHT],[1,0],[1,$RIGHT],[1,0],[1,$RIGHT],[1,0],[1,$RIGHT],[1,0],[1,$DOWN],[1,0],[1,$RIGHT],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$LEFT],[1,0],[1,$LEFT],[1,0],[1,$TAB],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$RIGHT],[1,0],[1,$TAB],[1,0],[1,$TAB],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$ENTER],[2,0]]"
FANG_PLAIN=1 FANG_VK_HEADLESS=1 FANG_MENU_LOG=1 FANG_SETTINGS="$SET" FANG_VK_SCRIPT="$SCRIPT1" FANG_VK_FRAMES=60 FANG_VK_CAPTURE="$D/launcher.ppm" \
  timeout 180 "$BIN" --launcher > "$D/case1.log" 2>&1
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
SCRIPT2="[[3,0],[1,$ESC],[2,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$LEFT],[1,0],[1,$TAB],[1,0],[1,$TAB],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$ENTER],[2,0],[1,$ESC],[4,0]]"
FANG_PLAIN=1 FANG_VK_HEADLESS=1 FANG_VK_MENU=1 FANG_MENU_LOG=1 FANG_SETTINGS="$SET" FANG_VK_SCRIPT="$SCRIPT2" FANG_VK_FRAMES=60 FANG_VK_CAPTURE="$D/pause.ppm" \
  timeout 180 "$BIN" --window > "$D/case2.log" 2>&1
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
  timeout 180 "$BIN" --window > "$D/case3.log" 2>&1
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
# Pause menu: DOWN to "Master Volume" on the first tab; TAB twice is Audio & HUD, whose rows 5 to 9 are Ballistics, Blueprints, Markers, Save and Reset.
VOL="$DOWN $DOWN $DOWN $DOWN"
AUDIO="$TAB $TAB"
SAVE="$DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $ENTER"
MORE=4096

# A settings file as the launcher writes it: the arguments replace lines of the defaults.
write_settings() {
  local f=$1 kv
  shift
  printf '%s\n' '# FangEngine settings' mode=survival resolution=1280x720 fullscreen=0 vsync=1 msaa=4 sound=1 volume=80 sensitivity=100 \
    view_distance=24 clouds=1 ao=1 bloom=1 grade=1 dash=1 debug_hud=0 time_preset=0 ballistics=mode blueprints=1 markers=mode \
    outfit_top=0 outfit_color=0 outfit_pants=0 outfit_pack=1 outfit_hat=0 outfit_hair=0 outfit_hair_color=0 outfit_skin=0 outfit_body=0 outfit_beard=0 > "$f"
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
    timeout 180 "$BIN" "$2" > "$D/$name.log" 2>&1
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
run reset "$(keys $ESC $AUDIO $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $ENTER $UP $ENTER)" -- --window
check reset "reset defaults then save: writes the defaults"

# Case 9: change, save, change back, save: the last value is in the file. Volume row 1 of the audio tab, Save row 7.
write_settings "$D/back.txt" $OWN
write_settings "$D/back.want" $OWN
run back "$(keys $ESC $AUDIO $DOWN $LEFT $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $ENTER $UP $UP $UP $UP $UP $UP $UP $RIGHT $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $DOWN $ENTER)" -- --window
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
# Blueprints build in both, unless the setting says no, and FANG_BLUEPRINT_BUILD wins over it (two more, after those: eight at once are too much for 8 GB)
write_settings "$D/noplans.txt" blueprints=0
run noplans "$(keys $LAUNCH)" -- --launcher & six=$!
write_settings "$D/plans.txt" mode=hardcore blueprints=0
run plans "$(keys $LAUNCH)" FANG_BLUEPRINT_BUILD=1 -- --launcher & seven=$!
# ... and, at the other end of the list: Zombie Royale one step to the left of arcade, Battle Royale two, the Test Map three
write_settings "$D/royale.txt"
run royale "$(keys $LEFT $LEFT $LAUNCH)" -- --launcher & nine=$!
write_settings "$D/testmap.txt"
run testmap "$(keys $LEFT $LEFT $LEFT $LAUNCH)" -- --launcher & eight=$!
wait $six $seven $eight $nine
write_settings "$D/undead.txt"
run undead "$(keys $LEFT $LAUNCH)" -- --launcher
logged arcade "session open .* survival=arcade .* blueprints=1" "launcher session: arcade builds with blueprints"
logged noplans "session open .* survival=arcade .* blueprints=0" "launcher session: not with Blueprint Building off"
logged plans "session open .* survival=hardcore .* blueprints=1" "launcher session: FANG_BLUEPRINT_BUILD=1 wins over the setting"
logged flies "session open mode=survival .* survival=arcade ballistics=1" "launcher session: arcade with Advanced Ballistics on"
logged flat "session open mode=hardcore .* survival=hardcore ballistics=0" "launcher session: FANG_BALLISTICS=0 wins over the mode and the setting"
logged hard "changed Game Mode -> Hardcore Survival" "launcher: hardcore survival is beside arcade"
logged hard "session open mode=hardcore .* survival=hardcore ballistics=1" "launcher session: hardcore, where bullets fly"
check hard "launcher: hardcore is kept"
logged arcade "session open mode=survival .* survival=arcade ballistics=0" "launcher session: a kept mode=survival is arcade, whatever the switch says"
logged royale "session open mode=royale .* survival=royale .* blueprints=0 decay=60" "launcher session: Battle Royale, without building, its houses not long left"
if grep -q "no town has room" "$D/royale.log"; then fail "launcher session: no town for a round"; else pass "launcher session: a town has room for the round"; fi
logged undead "session open mode=zombie-royale .* survival=zombie-royale .* blueprints=0 decay=100" "launcher session: Zombie Royale, without building"
logged testmap "session open mode=testmap .* survival=arcade" "launcher session: the Test Map, by arcade's rules"
if grep -q "the test map has no" "$D/testmap.log"; then fail "launcher session: something has no place on the Test Map"; else pass "launcher session: all has its place on the Test Map"; fi
logged hardenv "session open .* survival=hardcore ballistics=1" "window: FANG_HARDCORE=1 is hardcore"

# Case 12: from a session back to the launcher (row 7 of the pause menu), and out of it with ESC: the script starts again on each screen
SCRIPT4="[[3,0],[1,$ESC],[2,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$DOWN],[1,0],[1,$ENTER],[2,0]]"
FANG_PLAIN=1 FANG_VK_HEADLESS=1 FANG_VK_MENU=1 FANG_MENU_LOG=1 FANG_SETTINGS="$SET" FANG_VK_SCRIPT="$SCRIPT4" FANG_VK_FRAMES=60 \
  timeout 180 "$BIN" --window > "$D/case4.log" 2>&1
c4=$?
if [ $c4 -eq 0 ] && grep -q "return to launcher" "$D/case4.log" && grep -q "launcher open" "$D/case4.log" && grep -q "quit (esc)" "$D/case4.log"; then
  pass "return: session, launcher, quit"
else
  fail "return: failed (exit $c4); see $D/case4.log"
  grep "worldvk: menu:" "$D/case4.log" || tail -n 10 "$D/case4.log"
fi

# Cases 5a and 5b, begun first
wait $joins
c5=$?
if [ $c5 -eq 0 ] && grep -q '^name=Bob Miller$' "$O5/fang-online.txt" && grep -q '^word=sesame$' "$O5/fang-online.txt" && ! grep -q "sesame\|Miller" "$O5/settings.txt" "$D/case5.log"; then
  pass "online: name and password typed, kept apart from the settings"
else
  fail "online: typed rows (exit $c5); see $D/case5.log and $O5"
  grep "worldvk:" "$D/case5.log" | cut -c1-200 | tail -n 10
fi
logged case5 "menu: server 0 there Check 0/32 hardcore" "online: the list has the server of fang-servers.txt, found, and its mode"
logged case5 "menu: server 1 nobody" "online: ... and the other one, where nobody is"
logged case5 "worldvk: online: here " "online: chosen, password typed, in the game"
wait $stays
c5b=$?
if [ $c5b -eq 124 ] && [ "$(grep -c 'menu: server 0 ' "$D/case5b.log")" = 1 ] && grep -q "menu: server 0 there Check " "$D/case5b.log"; then
  pass "online: 25 s on the page of servers, and the server is found once and stays so"
else
  fail "online: the found server did not stay found (exit $c5b); see $D/case5b.log"
  grep "worldvk: menu:" "$D/case5b.log" | tail -n 10
fi
if [ $c5c -eq 0 ] && grep -q "not joined: Nobody answers" "$D/case5c.log" && ! grep -q "launched" "$D/case5c.log"; then
  pass "online: nobody there: JOIN says so and starts nothing"
else
  fail "online: JOIN without a server (exit $c5c); see $D/case5c.log"
fi
logged case5c "not added: Not an address" "online: what is no address is not added"
if grep -q '^added=ws://127.0.0.1:2/$' "$O5c/added.txt" && ! grep -q '^added=ws://127.0.0.1:1/$' "$O5c/added.txt"; then
  pass "online: an added server is kept, the file's are not"
else
  fail "online: added server; see $D/case5c.log and $O5c"
fi
if [ $c5d -eq 0 ] && grep -q "removed server 1" "$D/case5d.log" && ! grep -q '^added=' "$O5c/fang-online.txt"; then
  pass "online: Backspace takes an added server off the list"
else
  fail "online: removing (exit $c5d); see $D/case5d.log and $O5c"
fi
wait $homes
logged case5f "a server on this machine" "online: a server on this machine gets a row"
logged case5f "chose server 1" "online: ... and can be chosen"
logged case5e "worldvk: online: away who 0 .*could not connect" "online: without a server the game runs and tries again"

exit $rc
