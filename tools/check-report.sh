#!/bin/bash
# Checks reports from inside the game (docs/design/feedback.md, step 2) with build/worldvk.exe in hidden windows: F8 stops the game and files what was
# typed, the session replays the same through it, to the very picture the report has; a crash leaves a tape that crashes again.
# Usage (Git Bash): bash tools/check-report.sh     first: bash tools/wsl.sh tools/build-vk-win.sh; its folder is build/report-game/. About a minute.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
[ -f build/worldvk.exe ] || { echo "FAIL report: build/worldvk.exe not found: bash tools/wsl.sh tools/build-vk-win.sh"; exit 1; }
D=build/report-game; rm -rf $D; mkdir -p $D
for v in $(compgen -e FANG_); do unset "$v"; done
failed=0
verdict() { if [ "$1" = 0 ]; then echo "PASS report: $2"; else echo "FAIL report: $2"; failed=1; fi; }
# game NAME FRAMES SCRIPT TYPED [NAME=value ...]: a session with the reports' folder $D/NAME
game() {
  local n=$1 frames=$2 script=$3 typed=$4; shift 4
  env FANG_VK_HEADLESS=1 FANG_VK_VSYNC=0 FANG_VK_FPS=75 FANG_PLAIN=1 FANG_SURVIVAL=1 FANG_VK_LOOK=1 FANG_VK_CLOUDS=1 FANG_CARS=1 FANG_HOUSES=1 FANG_RELIEF=1 FANG_VK_FAR=1 \
    FANG_VK_SIZE=1280x720 FANG_VK_FRAMES=$frames FANG_VK_SCRIPT="$script" FANG_VK_TYPE="$typed" FANG_REPORT=1 FANG_REPORTS=$D/$n "$@" ./build/worldvk.exe --window > $D/$n.log 2>&1
  echo $? > $D/$n.rc
}
report() { local n=$1; shift; FANG_REPORTS=$D/$n bash tools/report.sh "$@"; }
wait20=$(printf '%200s' "")   # typed with the console shut: nothing but the time it takes
F2=1099511627776
# at night in a town: a report on what is far away, 400 frames more of the game, a second report (the letters are keys too, but not for the game)
game foot 640 "[[60,4],[60,36,3,0],[60,0,-3,0],[600,4,1,0]]" "$wait20~the zombie walks through this fence|~wasd second|" "FANG_CMD=tp town; time 22:30" FANG_VK_REPORT_AT=700,300 FANG_VK_REPORT_FORM=$D/form.ppm &
# edit mode: things put down before and after a report
game edit 460 "[[60,0],[4,$F2],[20,0,0,6],[4,1024],[40,0],[4,0,0,0,1],[20,0,9,0],[4,0,0,0,1],[150,0,1,0],[4,0,0,0,1],[20,0,-6,0],[4,0,0,0,1],[200,0]]" "$wait20~edits|" "FANG_CMD=tp town; time 12:00" &
game fly 420 "[[60,0],[360,4]]" "$wait20~the wing is blue|" FANG_SURVIVAL=0 FANG_VK_START=1595953,-212432,280,272,3 FANG_VK_AT_PLANE=1 &
# from the launcher: Enter on arcade; then in the game the menu (Escape), a slower mouse (second page) and a shorter view (Tab back, the first page), a report over the menu, on with the game
d="[1,8],[1,0]"; l="[1,1],[1,0]"; e="[1,64],[1,0]"
game menu 460 "[[4,0],[1,64],[60,0],[2,32768],[4,0],$d,$d,$e,$d,$d,$l,$l,[1,33554432],[1,0],[1,4],[1,0],$e,$d,$d,$d,$d,$l,$l,$l,[60,0],[2,32768],[30,0],[200,4,2,0]]" "$(printf '%130s' "")~the menu|" FANG_VK_LAUNCHER=1 FANG_SETTINGS=$D/settings.txt FANG_MENU_LOG=1 &
game early 90 "[[90,4]]" "$(printf '%20s' "")~early|" "FANG_CMD=tp town" &
game none 200 "[[60,4],[60,0]]" "" "FANG_CMD=tp town" "FANG_TAPE=$D/none.tape" &
game crash 900 "[[900,4]]" "$wait20\`crash|" "FANG_CMD=tp town" &
game later 900 "[[900,4]]" "$wait20\`crash later|" "FANG_CMD=tp town" &
wait
R=$D/foot/R1/report.txt
line() { grep -qE -- "$1" $R; verdict $? "$2"; }
line '^text the zombie walks through this fence$' "the text is what was typed"
line '^session S1$' "the session is named"
line '^thing .+ [0-9]+ m away' "what is pointed at is named ($(sed -n 's/^thing //p' $R))"
line '^pointer 700 300 of 1280 720$' "the pointer's place"
line '^times frames=[1-9]' "the frame times"
[ "$(ls $D/foot | tr '\n' ' ')" = "R1 R2 perf sessions " ] && grep -q '^text wasd second$' $D/foot/R2/report.txt; verdict $? "two reports in one session"
grep -q 'end 640' $D/foot/sessions/S1/tape; verdict $? "the session went on to its end"
! sed -n 's/^y //p' $D/foot/sessions/S1/tape | tr -d '\n' | grep -qE '7a|77617364'; verdict $? "nothing of what was typed is on the tape"
[ "$(cat $D/none.rc)" = 0 ] && [ -z "$(ls $D/none/sessions)" ] && [ -d $D/none/sessions ]; verdict $? "a session without a report leaves nothing"
P=$D/none/perf/P1.txt
[ "$(head -1 $P)" = "perf 1" ] && grep -q '^session S1$' $P && grep -qE '^s clock=[0-9]+ frame=[0-9]+ n=[0-9]+ ms=.* gpu=[1-9][0-9]* .* hour=.* machine=[0-9]+ own=[0-9]+$' $P; verdict $? "but its performance log stays, with the GPU's passes and the machine's load"
report none perf S1 > $D/perf.out 2>&1 && grep -qE '^[0-9]+ seconds, [0-9]+ of them slow' $D/perf.out; verdict $? "report.sh perf reads it"
tail -1 $D/none.tape | grep -q '^end 200'; verdict $? "FANG_TAPE has its copy"
[ "$(cat $D/crash.rc)" != 0 ] && [ "$(tail -1 $D/crash/sessions/S1/tape | cut -c1-2)" = "y " ]; verdict $? "a crash in a command leaves the command"
[ "$(cat $D/later.rc)" != 0 ] && tail -c 3 $D/later/sessions/S1/tape | grep -q ' c=$'; verdict $? "a crash in a frame leaves the frame"

# run OUT FOLDER WORDS...: tools/report.sh on one of the folders
run() { local o=$1; shift; report "$@" > $D/$o.out 2>&1; echo $? > $D/$o.status; }
run picture foot play R1 --full --picture $D/picture.png &
run check foot check R1 &
run second foot check R2 &
run early early check R1 &
run whole foot crash S1 &
run edited edit crash S1 &
run flown fly crash S1 &
run menued menu crash S1 &
run crashed crash crash S1 &
run died later crash S1 &
wait
result() { [ "$(cat $D/$1.status)" = $2 ] && grep -qE -- "$3" $D/$1.out; verdict $? "$4"; }
result check 0 '^R1: reproduced machine same frames=[0-9]+$' "the replay gets to the report's frame, the same"
printf 'tape 1\nbuild \033]0;x\007\ngo\nf c=0\n\033]0;x\007\n' > $D/bad.tape
bash tools/tape.sh play $D/bad.tape > $D/bad.out 2>&1; [ $? = 2 ] && ! grep -q "$(printf '\033')" $D/bad.out; verdict $? "a tape's control characters do not reach the terminal"
bash tools/tape.sh play $D/foot/sessions/S1/tape --frame 9999 > $D/far.out 2>&1; [ $? = 2 ]; verdict $? "a frame that is not on the tape is refused"
grep -q "^h $(sed -n 's/^frame //p' $D/early/R1/report.txt) " $D/early/sessions/S1/tape; verdict $? "the tape has the game's fingerprint at the report's very frame"
result early 0 '^R1: reproduced machine same' "a report in the first second is checked too"
[ -f $D/early/sessions/S1/tape ] && [ "$(ls $D/early | tr '\n' ' ')" = "R1 perf sessions " ]; verdict $? "(one report there)"
result second 0 '^R2: reproduced machine same' "and to the second one's"
result whole 0 '^same frames=640 of=640 ' "the whole session, through its two reports, is the same again"
result edited 0 '^same frames=460 of=460 ' "a session in edit mode, through a report, is the same again"
result flown 0 '^same frames=420 of=420 ' "a session at the airfield, without survival, through a report, is the same again"
[ -f $D/fly/R1/report.txt ]; verdict $? "and it has its report"
T=$D/menu/sessions/S1/tape
[ "$(grep -c '^settings ' $T)" -ge 5 ] && grep -q '^settings launcher=1;look=1;far_terrain=1;mode=survival' $T && [ "$(grep -c '^f.* p=1' $T)" -gt 60 ]; verdict $? "a session from the launcher has its settings, the changed ones and the pause on the tape"
result menued 0 '^same frames=460 of=460 ' "it is the same again, through menu and report"
[ -f $D/menu/R1/report.txt ]; verdict $? "and it has its report"
places=$(grep -c '^worldvk: edit: ' $D/edit.log); [ "$places" -ge 2 ]; verdict $? "edit mode did place things ($places lines)"
result crashed 3 '^died in the frame' "the crash in a command happens again"
result died 3 '^died in the frame' "the crash in a frame happens again"
report foot show R1 > $D/show.out 2>&1
[ -s $D/picture.png ] && cmp -s $D/picture.png $D/foot/R1/picture.png; verdict $? "the replay's picture is the report's, byte for byte (every frame drawn)"
exit $failed
