#!/bin/bash
# Records what the world sounds like (FANG_VK_SOUND=1, worldvk's sound.rs) in scripted runs, offscreen and without a sound device, and
# measures the recordings: loudness of each side for every second, holes, clicks. Nothing is played and no window opens.
# Usage (Git Bash): bash tools/hear-world.sh [drive|flight|flyby|walk|siege|hands|rain|wind|thunder|river|far]     first: tools/build-vk-rustc.sh, tools/hear.sh (its binary measures)
#   drive    beside a parked car, in, off, a corner, the handbrake, standing, out      flight   the autopilot's circuit in the cockpit
#   flyby    the autopilot's take-off seen by a camera that stands on the ground, with other aeroplanes about
#   walk     survival, on foot: running, sprinting, sneaking, over grass and road
#   siege    survival: in at a front door, shut it, five zombies beat it down, shots, and the end
#   hands    survival, before a bookshelf: search it, take all, an empty shotgun, a pistol and its reload, the bat, eat, drop, pick up
#   rain     held rain in the open, in a house and in a car, and then `weather clear`: it fails if the rain is not heard, not muffled, or stays
#   wind     `weather windy` on a clear day, then `weather blizzard`: it fails if the loudness does not follow the strength and its gusts
#   thunder  a held storm where three strikes fall, near and far: it fails if one has no thunder, a late or early one, or none in the recording
#   river    12 s below a waterfall, then a dry place far from any: it fails if the fall is not heard, or stays
#   far      survival on the Test Map, standing in the wind: a rifle 30, 300, 800 and 1500 m off, a burst and a pistol at 800 m, a charge at 1500 m: it fails if one
#            is not heard, comes earlier or later than sound takes, is not weaker than the nearer one, or not 10 dB(A) over the wind
#   (walk, siege and hands fail if an event is neither heard nor said to be silent; a click is no fault in them where a sound has just begun)
#   writes build/hear/world-NAME.wav, .png (a spectrogram), .txt (the measures) and .log (what was heard, second by second)
[ "$1" = "--help" ] && { sed -n '2,18p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
mkdir -p build/hear
export MSYS_NO_PATHCONV=1
record() { # NAME SCRIPT NAME=value...
  local n=$1 log; case $1 in walk|siege|hands|thunder|far) log=build/hear/world-$1.log ;; esac; echo "$2" > build/hear/world-$n.json; shift 2
  node bridge/snapshot.mjs --script build/hear/world-$n.json --out build/hear/world-$n-end.png -- wsl -d rattle -u root --cd "$W" -- env \
    VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib FANG_VK_SIZE=640x360 FANG_VK_VIEW=4 \
    FANG_PLAIN=1 FANG_VK_SOUND=1 FANG_VK_SOUND_LOG=1 FANG_VK_SOUND_WAV=build/hear/world-$n.wav "$@" build/worldvk-rustc > build/hear/world-$n.log 2>&1
  wsl -d rattle -u root --cd "$W" -- build/hear-rustc look build/hear/world-$n.wav $log > build/hear/world-$n.txt 2>&1
  echo $? > build/hear/world-$n.exit
}
ran=${*:-drive flight flyby walk siege hands rain wind thunder river far}
for r in $ran; do
  case $r in
    # keys: 65536 F, 4 forwards, 1 and 2 steer, 32 the handbrake, 8 backwards; a frame is 16 ms
    drive) record drive "[[60,0],[10,65536],[120,0],[110,4],[70,32],[100,0],[250,4],[60,5],[120,4],[120,0],[60,8],[120,0],[10,65536],[120,0]]" FANG_CARS=1 "FANG_CMD=tp car" & ;;
    flight) record flight "[[4000,0]]" FANG_AUTOPILOT=circuit FANG_FLIGHT_CAM=cockpit & ;;
    flyby) record flyby "[[3000,0]]" FANG_AUTOPILOT=takeoff FANG_FLIGHT_CAM=flyby FANG_TRAFFIC=12 & ;;
    # E is 1024, C 256, R 262144, the 2 key 4194304; a fifth number of 1 is the left mouse button; 898 to the side turns round
    # walk: along the road, then left and off it at a run: straight on, the zombies of the street have the player before there is any grass
    walk) record walk "[[60,0],[190,4],[1,0,-449],[125,20],[60,0],[2,256],[250,4],[2,256],[120,4],[60,0]]" FANG_SURVIVAL=1 FANG_HOUSES=1 "FANG_CMD=tp 0 0" & ;;
    siege) record siege "[[20,0],[2,1024],[25,0],[34,4],[1,0,898,0,2],[20,0,0,0,2],[2,1024,0,0,2],[900,0],$(for i in 1 2 3 4 5 6 7 8; do echo -n "[2,0,0,0,3],[28,0,0,0,2],"; done)[240,0]]" \
      FANG_SURVIVAL=1 FANG_HOUSES=1 FANG_SURVHUD_DEMO=carry "FANG_CMD=tp 910 -290; zombies 5" & ;;
    # the keys 1, 2, 3 and 7 are 2097152, 4194304, 8388608 and 68719476736, I is 8589934592 and X 128
    hands) record hands "[[80,0],[2,1024],[260,0],[2,1024],[60,0],[2,8388608],[90,0],[2,8589934592],[20,0],[2,128],[20,0],[2,8589934592],[60,0],[2,1024],[90,0],[2,68719476736],[20,0],[2,0,0,0,1],[40,0],[2,4194304],[20,0],[2,0,0,0,1],[60,0],[2,0,0,0,1],[60,0],[2,2097152],[20,0],[2,0,0,0,1],[30,0],[2,0,0,0,1],[40,0],[2,262144],[150,0]]" \
      FANG_SURVIVAL=1 FANG_HOUSES=1 FANG_SURVHUD_DEMO=carry FANG_CMD_AT=40 "FANG_CMD=give shotgun; tp 1085 -395" & ;;
    # the weather needs the richer look; `at N`: after the Nth frame
    rain) record rain "[[770,0],[10,65536],[1220,0]]" FANG_VK_LOOK=1 FANG_HOUSES=1 FANG_CARS=1 FANG_WEATHER=rain \
      "FANG_CMD=tp 0 0; at 375; tp 1085 -395; at 750; tp car; at 1150; weather clear" & ;;
    wind) record wind "[[2000,0]]" FANG_VK_LOOK=1 FANG_WEATHER=clear "FANG_CMD=tp 0 0; at 190; weather windy; at 1000; weather blizzard" & ;;
    # strikes are a function of the seed, the place and the time: 2279 units off at 3.6 s, 605 at 16.1 s, 5283 at 18.6 s
    thunder) record thunder "[[1700,0]]" FANG_VK_LOOK=1 FANG_WEATHER=storm "FANG_CMD=tp 4500 -18000" & ;;
    river) record river "[[1500,0]]" FANG_VK_LOOK=1 FANG_ISLAND=1 FANG_RELIEF=1 FANG_RIVERS=1 FANG_FLOW=1 FANG_WEATHER=clear "FANG_CMD=tp -106100 -43000; at 750; tp 0 0" & ;;
    far) record far "[[1660,0]]" FANG_SURVIVAL=1 FANG_TEST_MAP=1 FANG_HOUSES=1 "FANG_CMD=tp 0 0; at 100; shot rifle 30; at 250; shot rifle 300; at 420; shot rifle 800; at 680; shot rifle 1500; at 1050; shot ak 800; at 1056; shot ak 800; at 1062; shot ak 800; at 1240; shot pistol 800; at 1280; boom charge 50000 0" & ;;
    *) echo "unknown run $r" >&2; exit 2 ;;
  esac
done
wait
status=0
# every event has its sound or a line that says why it is silent, and what the run is there for did happen: heard LOG "KIND KIND ..."
heard() {
  sed 's/\[game\] //g' "$1" | awk -v must="$2" '
    BEGIN {
      want["shot"] = "gun/"; want["swing"] = "blow/swing"; want["dry"] = "handling/dry"; want["reload"] = "handling/(magazine|rounds)"
      want["reloaded"] = "handling/ready"; want["hit"] = "blow/hit"; want["hurt"] = "blow/bitten"; want["noticed"] = "_alert"; want["attack"] = "_attack"
      want["zombie died"] = "(walker|feral)_death"; want["player died"] = "player_death"; want["door"] = "door/(open|close)"; want["door hit"] = "door/struck"
      want["door broken"] = "door/broken"; want["tree creaks"] = "timber/creak"; want["tree falls"] = "timber/falls"; want["tree down"] = "timber/down"; want["house groans"] = "house/groan"; want["house cracks"] = "house/cracks"; want["house falls"] = "house/falls"; want["search started"] = "handling/search"; want["picked up"] = "pick_up"; want["used"] = "handling/eat"; want["dropped"] = "put_down" }
    /event at/ { sub(/.*event at [0-9.]+ s: /, ""); events[$0]++ }
    /silent at/ { sub(/.*silent at [0-9.]+ s: /, ""); sub(/ \(.*/, ""); silent[$0]++ }
    /once at/ { at = $0; sub(/.*once at /, "", at); at += 0; for (k in want) if ($0 ~ want[k]) sounds[k]++; if ($0 ~ /step\//) ground($0) }
    function ground(l) { g = l ~ /"wood", 1/ ? "wood" : l ~ /"road", 1/ ? "road" : l ~ /"road", 0/ ? "grass" : "other"; if (l ~ /step\/player/) under[g]++; if (l ~ /step\/player.*"force", 0.15/) sneaks++ }
    END {
      for (k in events) { line = line " " k " " events[k] "=" sounds[k] + 0 "+" silent[k] + 0 ","; if (events[k] != sounds[k] + silent[k]) bad = bad " " k "," }
      print "   events=sounds+silent:" line
      print "   steps of the player: road " under["road"] + 0 ", grass " under["grass"] + 0 ", wood " under["wood"] + 0 "; sneaking " sneaks + 0
      if (bad) print "FAIL neither heard nor said to be silent:" bad
      n = split(must, m, ","); for (i = 1; i <= n; i++) { have = m[i] == "road" || m[i] == "grass" || m[i] == "wood" ? under[m[i]] : m[i] == "sneaking" ? sneaks : events[m[i]]; if (!have) missing = missing " " m[i] "," }
      if (missing) print "FAIL the run is there for these, and they did not happen:" missing
      exit (bad || missing) ? 1 : 0 }'
}
# the weather's words in the log against the loudness of the same second in the recording: weathered RUN
weathered() {
  sed 's/\[game\] //g' build/hear/world-$1.log build/hear/world-$1.txt | awk -v run="$1" '
    function band(name) { return match($0, " " name ":-?[0-9]+") ? substr($0, RSTART + length(name) + 2, RLENGTH - length(name) - 2) + 0 : -120 }
    function of(patch, input,   s) { if (!match($0, "[|] " patch "/[^|]*")) return 0; s = substr($0, RSTART, RLENGTH); return match(s, " " input " [0-9.]+") ? substr(s, RSTART + length(input) + 2, RLENGTH - length(input) - 2) + 0 : 0 }
    function mean(what, b) { return n[what] ? sum[what, b] / n[what] : -999 }
    function must(ok, text) { print "   " (ok ? "" : "FAIL ") text; if (!ok) bad = 1 }
    /sound at/ { match($0, /sound at [0-9.]+/); t = int(substr($0, RSTART + 9, RLENGTH - 9) + 0.5) - 1
      rain[t] = of("rain", "rain"); house[t] = of("rain", "house"); cabin[t] = of("rain", "cabin"); wind[t] = of("gale", "wind"); driven[t] = of("gale", "driven") }
    /strike at/ { match($0, /units away, thunder at [0-9.]+/); split($0, w, " "); if ($0 ~ /to come/) { due[++strikes] = substr($0, RSTART + 23, RLENGTH - 23) + 0; for (i in w) if (w[i] == "units") away[strikes] = w[i - 1] } else left++ }
    /once at .*thunder\// { match($0, /once at [0-9.]+/); began[++thunders] = substr($0, RSTART + 8, RLENGTH - 8) + 0 }
    /^at=/ { sub(/4k[+]/, "4k"); t = substr($1, 4) + 0; last = t; low[t] = band("250"); mid[t] = band("1k"); upper[t] = band("2k"); high[t] = band("4k"); match($0, /left=-?[0-9.]+/); loud[t] = substr($0, RSTART + 5, RLENGTH - 5) + 0 }
    END {
      if (run == "rain") {
        for (t = 1; t <= last; t++) {
          if (t > last - 3) what = "after"; else if (rain[t] < 0.95 || rain[t - 1] < 0.95 || house[t] != house[t - 1] || cabin[t] != cabin[t - 1]) continue
          else what = house[t] ? "house" : cabin[t] ? "car" : "open"
          n[what]++; sum[what, "mid"] += mid[t]; sum[what, "upper"] += upper[t]; stays += what == "after" ? rain[t] : 0 }
        for (i = split("open house car after", w, " "); i > 0; i--) if (!n[w[i]]) must(0, "no second of rain: " w[i])
        o = mean("open", "mid"); h = mean("house", "mid"); c = mean("car", "mid"); a = mean("after", "mid")
        printf "   dB at 1 to 2 kHz: open %.0f, house %.0f, car %.0f, in the car after the rain %.0f; at 2 to 4 kHz: open %.0f, car %.0f\n", o, h, c, a, mean("open", "upper"), mean("car", "upper")
        must(c > a + 10 && o > a + 10, "the rain is heard, in the open and in a car")
        must(o > h + 10, "a house muffles it")
        must(mean("open", "upper") > mean("car", "upper") + 3, "a car muffles it (its engine has highs of its own)")
        must(stays == 0, "weather clear ends it")
      } else if (run == "wind") {
        for (t = 1; t <= last; t++) {
          of_t = (wind[t] + wind[t - 1]) / 2 # the log has the end of a second
          if (of_t > 0.1 && driven[t] < 0.1) { x = 20 * log(of_t) / log(10); y = mid[t]; k++; sx += x; sy += y; xx += x * x; yy += y * y; xy += x * y }
          if (driven[t] > 0.9) { n["snow"]++; sum["snow", "high"] += high[t] } else if (driven[t] == 0 && wind[t] > 0.5) { n["windy"]++; sum["windy", "high"] += high[t] } else if (wind[t] == 0) { calm += loud[t]; still++ } else continue
          if (wind[t] > most) { most = wind[t]; top = loud[t] } }
        r = k > 5 ? (k * xy - sx * sy) / sqrt((k * xx - sx * sx) * (k * yy - sy * sy)) : 0
        if (!still || !n["windy"] || !n["snow"]) must(0, "a calm, a windy and a blizzard second are needed: " still + 0 ", " n["windy"] + 0 ", " n["snow"] + 0)
        else {
          must(r > 0.85, sprintf("1 to 2 kHz follows the strength with its gusts: correlation %.2f over %d s without snow", r, k))
          must(top > calm / still + 8, sprintf("%.0f dB in the calm, %.0f in the strongest gust", calm / still, top))
          must(mean("snow", "high") > mean("windy", "high") + 5, sprintf("driven snow hisses: %.0f dB above 4 kHz against %.0f in the dry wind", mean("snow", "high"), mean("windy", "high"))) }
      } else {
        for (i = 1; i <= strikes; i++) {
          hit = 0; for (j = 1; j <= thunders; j++) if (!used[j] && began[j] - due[i] < 0.04 && due[i] - began[j] < 0.04) { hit = j; used[j] = 1; break }
          b = int(due[i]); if (b > last - 2) { must(hit, sprintf("strike %d units away: thunder due at %.2f s, the recording ends", away[i], due[i])); continue }
          before = low[b - 1]; after = low[b]; for (j = b + 1; j < b + 3; j++) if (low[j] > after) after = low[j]
          heard++
          must(hit && after > before + 5, sprintf("strike %d units away: thunder due at %.2f s, %s; %d dB at 250 to 500 Hz, %d the second before", away[i], due[i], hit ? sprintf("began at %.2f", began[hit]) : "NONE", after, before)) }
        for (j = 1; j <= thunders; j++) if (!used[j]) must(0, "a thunder without a strike at " began[j] " s")
        must(heard >= 3, heard + 0 " thunders looked at, " left + 0 " left out for louder ones") }
      exit bad }'
}
for r in $ran; do
  [ "$(cat build/hear/world-$r.exit)" = 0 ] || status=1
  echo "$r: $(grep '^whole' build/hear/world-$r.txt)"; grep '^FAIL\|cannot' build/hear/world-$r.txt build/hear/world-$r.log
  case $r in
    walk) heard build/hear/world-$r.log "road,grass,sneaking,noticed" || status=1 ;;
    siege) heard build/hear/world-$r.log "door,door hit,door broken,shot,hit,zombie died,hurt,noticed,attack,player died,wood" || status=1 ;;
    hands) heard build/hear/world-$r.log "search started,used,dropped,picked up,dry,swing,shot,reload,reloaded" || status=1 ;;
    rain|wind|thunder) weathered $r || status=1 ;;
    far) awk '
        { gsub(/\[game\] */, "") } # (snapshot.mjs puts it where a piece of the output begins, in the middle of a line too)
        /^begins=/ { split($2, e, "="); split($3, b, "="); over[++k] = e[2] - b[2]; next }
        /event at/ && /npc shot|explodes/ { match($0, /at [0-9.]+/); at[++n] = substr($0, RSTART + 3, RLENGTH - 3) + 0 }
        /once at/ && /(gun|report|blast)\// { match($0, /at [0-9.]+/); came[++m] = substr($0, RSTART + 3, RLENGTH - 3) + 0; match($0, /gain [0-9.]+/); gain[m] = substr($0, RSTART + 5, RLENGTH - 5) + 0; match($0, /(gun|report|blast)\/[a-z_]+/); name[m] = substr($0, RSTART, RLENGTH) }
        END { split("30 300 800 1500 800 800 800 800 1500", far, " "); for (i = 1; i <= 9; i++) { late = far[i] > 60 ? far[i] / 342 : 0; took = came[i] - at[i]; ok = i <= m && took - late < 0.08 && late - took < 0.08 && gain[i] > 0 && (i == 1 || i > 4 || gain[i] < gain[i - 1]) && (over[i] >= 10 || i == 6 || i == 7) # (the burst goes on in those two)
         
          printf "   %s%s, %d m: heard after %.2f s (sound takes %.2f), gain %.3f, %.0f dB(A) over the wind\n", ok ? "" : "FAIL ", name[i], far[i], took, late, gain[i], over[i]; if (!ok) bad = 1 } exit bad || n != 9 }' build/hear/world-far.txt build/hear/world-far.log || status=1 ;;
    river) awk '/^at=/ { t = substr($1, 4) + 0; match($0, /left=-?[0-9.]+/); l = substr($0, RSTART + 5, RLENGTH - 5) + 0; if (t >= 3 && t < 11) { a += l; n++ } else if (t >= 14) { b += l; m++ } }
      END { if (!n || !m) { print "FAIL nothing recorded"; exit 1 } ok = a / n > -45 && a / n > b / m + 10; printf "%s the fall is heard, and only there: %.0f dB below it, %.0f far away\n", ok ? "PASS" : "FAIL", a / n, b / m; exit !ok }' build/hear/world-river.txt || status=1 ;;
  esac
done
exit $status
