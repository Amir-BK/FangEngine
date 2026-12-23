#!/bin/bash
# Checks sessions and reports of rattlib programs (docs/design/feedback.md, step 3) as they are used: build/rollervk.exe in a hidden window, played by
# a stand-in gamepad (tools/fixtures/fakepad), with a report by F8 and its replay; and on Linux runs that fail and programs that die.
# Usage (Git Bash): bash tools/check-rattlib-report.sh     about 40 s; first: bash tools/wsl.sh TARGET=rollervk tools/build-vk-win.sh and
#   bash tools/wsl.sh tools/build-rattlib.sh. Its folder is build/rattlib-report/. What the library does by itself is in rattlibcheck.
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
D=build/rattlib-report
if [ "$1" = --linux ]; then # its other half, in the WSL distro
  set -e
  rustc --edition 2021 -O -L dependency=build --extern rattlib=build/librattlib.rlib -o build/dies-rustc tools/fixtures/dies/main.rs
  bash tools/build-stamp.sh > build/dies-rustc.build
  set +e
  export FANG_REPORT=1
  printf 'wait 10\nwait 30\nexpect frame 40\n' > $D/dies.txt
  printf 'wait 1\nexpect coins 0\nup 30\nexpect coins 5   # it is not\nshot build/no-such-folder/x.png\n' > $D/fails.txt
  FANG_REPORTS=$D/dies build/dies-rustc --run $D/dies.txt > $D/dies.log 2>&1; echo $? > $D/dies.rc
  FANG_REPORTS=$D/abort FANG_DIES=abort build/dies-rustc --run $D/dies.txt > $D/abort.log 2>&1; echo $? > $D/abort.rc
  FANG_REPORTS=$D/missing FANG_DIES=missing build/dies-rustc --run $D/dies.txt > $D/missing.log 2>&1; echo $? > $D/missing.rc
  FANG_REPORTS=$D/fails build/roller-rustc --run $D/fails.txt > $D/fails.log 2> $D/fails.err; echo $? > $D/fails.rc
  FANG_REPORTS=$D/fails build/roller-rustc --run $D/fails.txt > /dev/null 2>&1
  FANG_REPORT=0 build/roller-rustc --run $D/fails.txt > $D/plain.log 2>/dev/null
  unset FANG_REPORT
  FANG_REPORTS=$D/dies bash tools/report.sh crash S1 > $D/dies.again 2>&1; echo $? >> $D/dies.rc
  FANG_REPORTS=$D/fails bash tools/report.sh check R1 > $D/fails.again 2>&1; echo $? >> $D/fails.rc
  exit 0
fi
for f in build/rollervk.exe build/roller-rustc build/librattlib.rlib; do [ -f $f ] || { echo "FAIL rattlib-report: $f not found (--help)"; exit 1; }; done
for v in $(compgen -e FANG_); do unset "$v"; done
rm -rf $D; mkdir -p $D
failed=0
verdict() { if [ "$1" = 0 ]; then echo "PASS rattlib-report: $2"; else echo "FAIL rattlib-report: $2"; failed=1; fi; }
bash tools/wsl.sh tools/check-rattlib-report.sh --linux > $D/linux.log 2>&1 &
cat > $D/build.sh <<'S'
cd "$(dirname "$0")/../.."
rustc --edition 2021 -O --target x86_64-pc-windows-gnu -C linker=x86_64-w64-mingw32-gcc --crate-type cdylib --crate-name xinput1_4 -o build/rattlib-report/xinput1_4.dll tools/fixtures/fakepad/lib.rs
S
bash tools/wsl.sh $D/build.sh || { echo "FAIL rattlib-report: the stand-in gamepad does not build"; exit 1; }
cp build/rollervk.exe build/rollervk.build $D/
# game NAME FRAMES TYPED [NAME=value ...]
game() {
  local n=$1 frames=$2 typed=$3; shift 3
  env FANG_REPORT=1 FANG_REPORTS=$D/$n FANG_PAD=1 FANG_VK_HEADLESS=1 FANG_VK_FRAMES=$frames FANG_VK_TYPE="$typed" "$@" timeout 60 $D/rollervk.exe --window > $D/$n.log 2>&1
  echo $? > $D/$n.rc
}
game person 300 "$(printf '%140s' '')~the coin is late|$(printf '%40s' '')~again|" FANG_VK_REPORT_AT=320,170 FANG_VK_REPORT_FORM=$D/form.png &
game none 100 "" "FANG_TAPE=$D/none.tape" &
wait
R=$D/person/R1; S=$D/person/sessions/S1/tape
grep -qx 'text the coin is late' $R/report.txt && grep -qx 'program rollervk' $R/report.txt && grep -q '^state coins=' $R/report.txt; verdict $? "F8 files the line, the program and its state"
grep -qE '^thing [a-z0-9]+ \((sphere|cube|cylinder)\)$' $R/report.txt; verdict $? "the thing under the pointer has its name ($(sed -n 's/^thing //p' $R/report.txt))"
grep -q ' name=ball ' $R/look.txt && [ -s $R/picture.png ] && [ -s $D/form.png ]; verdict $? "what is seen, a picture, and the form was shown"
[ -f $D/person/R2/report.txt ] && [ "$(grep -c '^tick ' $S)" = 300 ] && [ "$(tail -1 $S)" = "# end" ]; verdict $? "a second report, and the session goes on to its end"
grep -q 'mouse=' $S && grep -q ' up' $S; verdict $? "the gamepad's motion and keys are on the tape"
[ -z "$(ls $D/none/sessions)" ] && [ "$(tail -1 $D/none.tape)" = "# end" ]; verdict $? "a session without a report leaves nothing; FANG_TAPE has its copy"
F=$(sed -n 's/^frame //p' $R/report.txt)
bash tools/tape.sh play $S > $D/whole.log 2>&1; [ $? = 0 ] && tail -1 $D/whole.log | grep -qx 'same frames=300'; verdict $? "the whole session plays the same"
bash tools/tape.sh play $S --frame $F --picture $D/again.png > $D/part.log 2>&1; [ $? = 0 ] && cmp -s $D/again.png $R/picture.png; verdict $? "its picture at the report's frame is the report's, byte for byte"
FANG_REPORTS=$D/person bash tools/report.sh check R1 > $D/check.log 2>&1; [ $? = 0 ] && grep -q "^reproduced machine same frames=$F" $R/log.txt; verdict $? "report.sh check: reproduced"
awk '/^tick.* up/ { if (++n > 20 && n < 40) sub(/ up( |$)/, " ") } { print }' $S > $D/other.tape
sed '/^tick/{s/^tick 0\.00[0-9]*/tick 0.0123/;}' $S > $D/slower.tape
bash tools/tape.sh play $D/slower.tape > $D/slower.log 2>&1; [ $? = 1 ] && tail -1 $D/slower.log | grep -qx different; verdict $? "other time steps are found out"
bash tools/tape.sh play $D/other.tape > $D/other.log 2>&1; [ $? = 1 ]; verdict $? "a key let go for 19 frames is found out"
lines() { [ "$(tr '\n' ' ' < $D/$1.rc)" = "$2 " ]; }
lines dies "101 3" && grep -qx 'died frame=20' $D/dies.log && [ "$(tail -1 $D/dies/sessions/S1/tape)" = "# died frame=20" ]; verdict $? "a program that panics says the frame, leaves its session and dies there again"
[ "$(cat $D/abort.rc)" != 0 ] && [ "$(tail -1 $D/abort/sessions/S1/tape)" = "expect frame 40" ]; verdict $? "one that aborts leaves its session too"
lines missing "2" && [ -z "$(ls $D/missing/sessions)" ]; verdict $? "one that lacks a file refuses, and leaves nothing"
lines fails "1 0" && [ "$(ls $D/fails | tr '\n' ' ')" = "R1 sessions " ] && [ "$(ls $D/fails/sessions)" = S1 ]; verdict $? "a failed run files one report, and only one"
grep -qx 'failed expect="coins 5"' $D/fails/R1/report.txt && grep -q '^note machine again frame=31 commit=' $D/fails/R1/log.txt && grep -q '^reproduced machine' $D/fails/R1/log.txt; verdict $? "its report has what failed, that it came again, and that it is reproduced"
cmp -s $D/fails.log $D/plain.log; verdict $? "the text of a run is the same with reports and without"
exit $failed
