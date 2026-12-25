#!/bin/bash
# Checks tools/report.sh on made-up data, without the game: a folder under build/ with a space in its name, sample sessions and reports
# made here, and a stub in place of tape.sh (TAPE_SH) that prints its arguments and exits with STUB_RC.
# Usage: bash tools/check-report-tool.sh     prints PASS or FAIL per case; exit 1 on any FAIL. Needs no game and no GPU (node, for the picture: SKIP without it).
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
ROOT=$PWD
D=$ROOT/build/report-check; rm -rf "$D"; mkdir -p "$D"
F="$D/Fang Reports"; mkdir -p "$F"
export FANG_REPORTS=$F TAPE_SH=$D/stub.sh
unset FANG_OWNER FANG_WHO
passed=0; failed=0
ok() { if [ "$2" = 0 ]; then passed=$((passed + 1)); echo "PASS report-tool: $1"; else failed=$((failed + 1)); echo "FAIL report-tool: $1"; fi; }
contains() { printf '%s\n' "$1" | grep -qF -- "$2"; }
esc=$(printf '\033')
noesc() { ! printf '%s' "$1" | grep -q "$esc"; }
rep() { bash "$ROOT/tools/report.sh" "$@"; }
tape_file() {  # FILE FRAMES [end]: a tape of version 1 with FRAMES frames, ended or not
  local i=0
  { echo "tape 1"; echo "build commit=0123456789ab changed=no"; echo go
    while [ $i -lt "$2" ]; do echo f; i=$((i + 1)); done
    [ -n "$3" ] && echo "end ok"; } > "$1"
}
cat > "$D/stub.sh" <<'EOF'
#!/bin/bash
# stands in for tape.sh: prints its arguments, then a diverged line; exits with STUB_RC
printf 'stub:'; for a in "$@"; do printf ' [%s]' "$a"; done; echo
echo "diverged frame 2 in chunks"
[ -f "${STUB_EXTRA:-/nonexistent}" ] && cat "$STUB_EXTRA"   # lines the run printed too, for the fail lines of a rattlib report
exit "${STUB_RC:-0}"
EOF
chmod +x "$D/stub.sh"

# sample sessions: S1 and S2 crashed (no end; S2 just now, so not yet listed), S3 ended
tape_file "$D/s1.tape" 2; mkdir -p "$F/sessions/S1"; cp "$D/s1.tape" "$F/sessions/S1/tape"; touch -d '10 minutes ago' "$F/sessions/S1/tape"
tape_file "$D/s2.tape" 2; mkdir -p "$F/sessions/S2"; cp "$D/s2.tape" "$F/sessions/S2/tape"
tape_file "$D/s3.tape" 3 end; mkdir -p "$F/sessions/S3"; cp "$D/s3.tape" "$F/sessions/S3/tape"; touch -d '10 minutes ago' "$F/sessions/S3/tape"

# an empty folder and a missing one: say so, exit 0
mkdir -p "$D/empty folder"
out=$(FANG_REPORTS="$D/empty folder" rep list); rc=$?
[ "$rc" = 0 ] && contains "$out" "no reports"; ok "list: an empty folder is said so, exit 0" $?
out=$(FANG_REPORTS="$D/missing folder" rep list); rc=$?
[ "$rc" = 0 ] && contains "$out" "no folder"; ok "list: a missing folder is said so, exit 0" $?

# filing: a report on a session, and on a tape file (copied into a new session)
out=$(rep new S1 2 "zombie walks through the fence" 2>&1); rc=$?
[ "$rc" = 0 ] && [ "$out" = R1 ] && grep -qx 'session S1' "$F/R1/report.txt" && grep -qx 'frame 2' "$F/R1/report.txt"; ok "new: R1 on S1 frame 2" $?
rep new S3 3 "second report" > /dev/null; ok "new: R2 on S3" $?
cksum1=$(cksum < "$F/R1/report.txt")
out=$(rep list); rc=$?
[ "$rc" = 0 ] && contains "$out" 'R1  new  S1 frame 2  "zombie walks through the fence"' && contains "$out" 'R2  new  S3 frame 3  "second report"'; ok "list: the reports, newest last, with state, session, frame and text" $?
contains "$out" "S1  crashed?  frames=2  (play it: bash tools/report.sh crash S1)" && ! contains "$out" "S2  crashed?" && ! contains "$out" "S3  crashed?"; ok "list: crashed sessions, a fresh one and an ended one not listed" $?
out=$(rep show R1); rc=$?
[ "$rc" = 0 ] && contains "$out" 'they said: "zombie walks through the fence"' && contains "$out" "state: new" && contains "$out" "tape: " && contains "$out" "picture: none"; ok "show: what a tester said, the state, the tape, no picture" $?

# play, crash: the stub gets the tape and the frame; its status passes on
out=$(rep play R1 2>&1); rc=$?
[ "$rc" = 0 ] && contains "$out" "[--frame] [2]" && contains "$out" "[play]"; ok "play: the report's frame, status 0 passed on" $?
out=$(rep play R1 --frame 1 2>&1)
contains "$out" "[--frame] [1]"; ok "play: --frame overrides the report's frame" $?
out=$(rep play R1 --picture out.png 2>&1)
contains "$out" "[--picture] [$ROOT/out.png]"; ok "play: --picture given as an absolute path" $?
out=$(STUB_RC=2 rep play R1 2>&1); rc=$?
[ "$rc" = 2 ]; ok "play: status 2 passed on" $?
out=$(STUB_RC=1 rep crash S1 2>&1); rc=$?
[ "$rc" = 1 ] && contains "$out" "[play]" && ! contains "$out" "[--frame]"; ok "crash: the whole tape, status 1 passed on" $?
out=$(rep crash S9 2>&1); rc=$?
[ "$rc" = 2 ]; ok "crash: no such session, exit 2" $?

# check: reproduced, not-reproduced, cannot play (nothing appended)
out=$(STUB_RC=0 rep check R1 2>&1); rc=$?
[ "$rc" = 0 ] && grep -qx 'reproduced machine same frames=2' "$F/R1/log.txt"; ok "check: reproduced machine same frames=N" $?
out=$(STUB_RC=1 rep check R2 2>&1); rc=$?
[ "$rc" = 1 ] && grep -q '^not-reproduced machine diverged frame 2 in chunks' "$F/R2/log.txt"; ok "check: not-reproduced machine with the diverged line" $?
rep new S1 1 "third report" > /dev/null
out=$(STUB_RC=2 rep check R3 2>&1); rc=$?
[ "$rc" = 2 ] && [ ! -f "$F/R3/log.txt" ]; ok "check: cannot play, exit 2, nothing appended" $?

out=$(STUB_RC=4 rep check R3 2>&1); rc=$?
[ "$rc" = 4 ] && grep -qx 'not-reproduced machine the replay died before frame 1' "$F/R3/log.txt"; ok "check: a replay that died on the way, not-reproduced" $?

# the owner's decisions: refused without FANG_OWNER
for w in approve decline seen; do
  out=$(rep $w R1 2>&1); rc=$?
  [ "$rc" = 1 ] && contains "$out" "owner's decision"; ok "$w: refused for an agent (no FANG_OWNER)" $?
done
out=$(rep fixed R1 --commit abc1234 2>&1); rc=$?
[ "$rc" = 1 ] && contains "$out" "approve"; ok "fixed: refused from state reproduced, says what is missing" $?
out=$(FANG_OWNER=1 rep approve R1 "looks right" 2>&1); rc=$?
[ "$rc" = 0 ] && grep -qx 'approved owner looks right' "$F/R1/log.txt"; ok "approve: the owner's line in the log" $?
out=$(STUB_RC=1 rep check R1 2>&1)
out=$(rep list); contains "$out" 'R1  approved  S1 frame 2'; ok "state stays approved after a machine check" $?
grep -q '^note machine diverged' "$F/R1/log.txt"; ok "check on an approved report: a note, not a state" $?
out=$(rep fixed R1 --commit xyz 2>&1); rc=$?
[ "$rc" = 2 ]; ok "fixed: a SHA that is not hex, exit 2" $?
out=$(rep fixed R1 2>&1); rc=$?
[ "$rc" = 2 ]; ok "fixed: no --commit, exit 2" $?
out=$(rep fixed R1 --commit abc1234 "the fix" 2>&1); rc=$?
[ "$rc" = 0 ] && grep -qx 'fixed agent commit=abc1234 the fix' "$F/R1/log.txt"; ok "fixed: from approved, with the commit" $?
out=$(FANG_OWNER=1 rep decline R2 2>&1); rc=$?
out=$(FANG_WHO='te st!' rep note R2 "a note" 2>&1); rc=$?
grep -qx 'note test a note' "$F/R2/log.txt" && out=$(rep list --all) && contains "$out" 'R2  declined  S3 frame 3'; ok "note: the writer's name cleaned, the state kept" $?
out=$(rep list); ! contains "$out" "R2  "; ok "list: declined left out without --all" $?

# new: a tape file is copied into a new session; bad frames and bad sessions are refused
cp "$D/s3.tape" "$D/good.tape"
out=$(rep new "$D/good.tape" 2 "from a tape file" 2>&1); rc=$?
[ "$rc" = 0 ] && [ "$out" = R4 ] && [ -f "$F/sessions/S4/tape" ] && grep -qx 'session S4' "$F/R4/report.txt" && grep -qx 'build commit=0123456789ab changed=no' "$F/R4/report.txt"; ok "new: a tape file copied to sessions/S4, the build taken from it" $?
out=$(rep new S1 3 "too far" 2>&1); rc=$?
[ "$rc" = 2 ] && [ ! -d "$F/R5" ]; ok "new: frame past the end of the tape, exit 2, nothing filed" $?
out=$(rep new S1 0 "no frame" 2>&1); rc=$?
[ "$rc" = 2 ]; ok "new: frame 0, exit 2" $?
out=$(rep new ../../x 1 "escape" 2>&1); rc=$?
[ "$rc" = 2 ]; ok "new: a session value like ../../x refused" $?
out=$(rep new S1 1 "$(printf 'esc \033[31m red\a text\tend')" 2>&1); rc=$?
[ "$rc" = 0 ] && [ "$out" = R5 ] && noesc "$(cat "$F/R5/report.txt")" && grep -qxF 'text esc [31m red textend' "$F/R5/report.txt"; ok "new: escape characters and tabs leave the text" $?

# a report made by hand: its text, a picture as PPM, and a session value that is not one
mkdir -p "$F/R6"
printf 'report 1\ntext the wall \033[2Jgone\nsession S3\nframe 2\nbuild commit=0123456789ab changed=no\n' > "$F/R6/report.txt"
printf 'P6\n2 1\n255\n' > "$F/R6/picture.ppm"; printf '\377\000\000\000\377\000' >> "$F/R6/picture.ppm"
out=$(rep list); rc=$?
[ "$rc" = 0 ] && noesc "$out" && contains "$out" 'R6  new  S3 frame 2  "the wall [2Jgone"'; ok "list: escape characters in a report's text do not reach the output" $?
out=$(rep show R6 2>&1); rc=$?
[ "$rc" = 0 ] && noesc "$out" && contains "$out" 'they said: "the wall [2Jgone"'; ok "show: the same, with the tester's line" $?
if command -v node > /dev/null; then
  out=$(rep show R6 2>&1)
  p=$F/R6/picture.png
  [ -s "$p" ] && [ ! -f "$F/R6/picture.ppm" ] && [ "$(head -c 4 "$p" | od -An -tx1 | tr -d ' \n')" = 89504e47 ] && contains "$out" "picture: "; ok "show: a 2x1 PPM made into a PNG, the PPM removed" $?
else
  echo "SKIP report-tool: the picture (no node here)"
fi
mkdir -p "$F/R7"; printf 'report 1\ntext bad session\nsession ../../x\nframe 1\n' > "$F/R7/report.txt"
out=$(rep play R7 2>&1); rc=$?
[ "$rc" = 2 ]; ok "play: a session value like ../../x refused, exit 2" $?
out=$(rep check R7 2>&1); rc=$?
[ "$rc" = 2 ] && [ ! -f "$F/R7/log.txt" ]; ok "check: the same refused, nothing appended" $?
out=$(rep list 2>&1); rc=$?
[ "$rc" = 0 ] && contains "$out" "R7  unreadable" && contains "$out" "R6  new"; ok "list: a report with a bad session value is called unreadable, the others are listed" $?

# tape.sh on a rattlib session: a made-up program (BIN) prints fake.out and exits with fake.rc; its arguments are shown
cat > "$D/fake-prog" <<'EOF'
#!/bin/bash
# stands in for a rattlib program: prints its arguments, FANG_REPORT, the file fake.out; writes the --shot file; exits with fake.rc
h=$(dirname "$0")
echo "fake: args: $*"; echo "fake: FANG_REPORT=${FANG_REPORT-unset}"
prev=; for a in "$@"; do [ "$prev" = --shot ] && echo png > "$a"; prev=$a; done
cat "$h/fake.out"; exit "$(cat "$h/fake.rc")"
EOF
chmod +x "$D/fake-prog"
fake() { printf '%b' "$1" > "$D/fake.out"; echo "${2:-0}" > "$D/fake.rc"; }   # what the program prints (%b escapes) and its status
tp() { BIN=$D/fake-prog bash "$ROOT/tools/tape.sh" "$@"; }
ratt() {  # FILE TICKS TAIL: a rattlib session with TICKS ticks, and TAIL as its last line (may be empty)
  local i=0
  { echo "# session 1 program=rc-prog size=64x36 commit=0123456789ab changed=no"
    while [ $i -lt "$2" ]; do echo "tick 0.0$((i + 1))"; i=$((i + 1)); done
    [ -n "$3" ] && echo "$3"; } > "$1"
}
ratt "$D/r3.tape" 3 ""; printf 'same state=1\n# end\n' >> "$D/r3.tape"
ratt "$D/r3died.tape" 3 "# died frame=2"
ratt "$D/r3cut.tape" 3 ""
ratt "$D/r3end.tape" 3 "# end"

fake "done frames=3\nx\033[2Jy\n"; out=$(tp play "$D/r3.tape"); rc=$?
[ "$rc" = 0 ] && [ "$(tail -n 1 <<< "$out")" = "same frames=3" ] && contains "$out" "fake: args: --run" && noesc "$out" && contains "$out" "x[2Jy" && contains "$out" "played with unknown"; ok "tape.sh play: the same run is same frames=N, exit 0, the escapes cleaned, the note of the build" $?
fake "done frames=3\nfail frame=2 line=5 same: state x=2\n" 101; out=$(tp play "$D/r3.tape"); rc=$?
[ "$rc" = 1 ] && [ "$(tail -n 1 <<< "$out")" = different ]; ok "tape.sh play: a fail same line is different, exit 1" $?
fake "done frames=3\nfail frame=1 check=\"x\"\n"; out=$(tp play "$D/r3end.tape"); rc=$?
[ "$rc" = 0 ] && [ "$(tail -n 1 <<< "$out")" = "played frames=3" ]; ok "tape.sh play: no same step, a failed check is not a difference: played frames=N, exit 0" $?
fake "done frames=2\n"; out=$(tp play "$D/r3.tape" --frame 2); rc=$?
[ "$rc" = 0 ] && [ "$(tail -n 1 <<< "$out")" = "played frames=2" ]; ok "tape.sh play: a same step after the frame played is not counted" $?
fake "died frame=2\n" 101; out=$(tp play "$D/r3died.tape"); rc=$?
[ "$rc" = 3 ] && [ "$(tail -n 1 <<< "$out")" = "died in the frame the session did not finish" ]; ok "tape.sh play: died in the frame the session did not finish, exit 3" $?
fake "died frame=3\n" 101; ratt "$D/r3nul.tape" 3 ""; out=$(tp play "$D/r3nul.tape"); rc=$?
[ "$rc" = 3 ]; ok "tape.sh play: no end line, died at its last tick: exit 3" $?
fake "died frame=1\n" 101; out=$(tp play "$D/r3died.tape"); rc=$?
[ "$rc" = 4 ] && [ "$(tail -n 1 <<< "$out")" = "died elsewhere" ]; ok "tape.sh play: died in another frame, exit 4" $?
fake "" 1; out=$(tp play "$D/r3end.tape"); rc=$?
[ "$rc" = 4 ] && [ "$(tail -n 1 <<< "$out")" = "died without saying where" ]; ok "tape.sh play: no done line and no died line, the program's status 1: exit 4" $?
fake "" 2; out=$(tp play "$D/r3end.tape"); rc=$?
[ "$rc" = 2 ]; ok "tape.sh play: no done line and the program's status 2: exit 2" $?
ratt "$D/rshot.tape" 2 ""; printf '  shot p.png\n' >> "$D/rshot.tape"
fake "done frames=2\n"; out=$(tp play "$D/rshot.tape"); rc=$?
[ "$rc" = 2 ] && ! contains "$out" "fake: args"; ok "tape.sh play: a shot step refused before the program runs, exit 2" $?
printf '# session 1 program=../x size=1x1\ntick 0.1\n# end\n' > "$D/badname.tape"
out=$(tp play "$D/badname.tape"); rc=$?
[ "$rc" = 2 ] && ! contains "$out" "fake: args"; ok "tape.sh play: a program name like ../x refused, exit 2" $?
out=$(tp play "$D/r3.tape" --frame 4 2>&1); rc=$?
[ "$rc" = 2 ] && ! contains "$out" "fake: args" && contains "$out" "only 3 frames"; ok "tape.sh play: --frame beyond the ticks refused, exit 2" $?
out=$(tp play "$D/r3.tape" --frame x); rc=$?
[ "$rc" = 2 ]; ok "tape.sh play: --frame that is not a number refused, exit 2" $?
fake "done frames=2\n"; rm -f "$D/pic-out.png"; out=$(tp play "$D/r3.tape" --frame 2 --picture "$D/pic-out.png" --full); rc=$?
[ "$rc" = 0 ] && contains "$out" "fake: args: --run" && contains "$out" "--until 2" && contains "$out" "--shot " && [ -s "$D/pic-out.png" ] && contains "$out" "picture "; ok "tape.sh play: --until and --shot passed, the picture moved to its place, --full accepted" $?
out=$(BIN= bash "$ROOT/tools/tape.sh" play "$D/r3.tape" 2>&1); rc=$?
[ "$rc" = 2 ] && contains "$out" "build it with"; ok "tape.sh play: no program built, exit 2 and the way to build it" $?
out=$(FANG_REPORT=1 BIN=$D/fake-prog bash "$ROOT/tools/tape.sh" play "$D/r3.tape" 2>&1)
contains "$out" "fake: FANG_REPORT=unset"; ok "tape.sh play: the program runs with FANG_REPORT unset" $?
out=$(tp show "$D/r3.tape"); rc=$?
[ "$rc" = 0 ] && contains "$out" "session 1 program=rc-prog" && contains "$out" "frames 3" && contains "$out" "ended"; ok "tape.sh show: the header, the frames and ended" $?
out=$(tp show "$D/r3died.tape"); contains "$out" "died frame=2"; ok "tape.sh show: died frame=N from the last line" $?
out=$(tp show "$D/r3cut.tape"); contains "$out" "cut off (no end)"; ok "tape.sh show: cut off when there is no end" $?
printf '# session 1 program=rc-prog\nsame state=1\n# end\n' > "$D/script.tape"; out=$(tp show "$D/script.tape"); contains "$out" "script"; ok "tape.sh show: a script without ticks says script" $?
printf 'hello\n' > "$D/notape.txt"; out=$(tp show "$D/notape.txt" 2>&1); rc=$?
[ "$rc" = 2 ] && contains "$out" "not a tape of version 1"; ok "tape.sh: a file that is no tape is still refused by the old check" $?

# trouble with the engine: no session, the files copied; the limits are checked before anything is made
printf 'fn main() {}\n' > "$D/prog.rs"; printf 'x\n' > "$D/other.rs"
mkdir -p "$D/dir-a" "$D/dir-b"; printf 'y\n' > "$D/dir-a/prog.rs"; printf 'z\n' > "$D/dir-b/prog.rs"
head -c 65537 /dev/zero > "$D/big.bin"; head -c 65536 /dev/zero > "$D/ok.bin"
for i in 1 2 3 4 5; do printf '%s\n' "$i" > "$D/five$i.rs"; done
out=$(rep trouble --about "the draw call" --file "$D/prog.rs" "the page says $(printf 'bad\033[31m X')" 2>&1); rc=$?
[ "$rc" = 0 ] && [ "$out" = R8 ] && grep -qx 'kind trouble' "$F/R8/report.txt" && grep -qx 'about the draw call' "$F/R8/report.txt" && grep -q '^build ' "$F/R8/report.txt" && grep -qxF 'text the page says bad[31m X' "$F/R8/report.txt" && noesc "$(cat "$F/R8/report.txt")" && ! grep -q '^session ' "$F/R8/report.txt" && cmp -s "$D/prog.rs" "$F/R8/files/prog.rs"; ok "trouble: R8 with kind, about, build; the text cleaned; the file copied under its name" $?
out=$(rep trouble --file "$D/big.bin" "too big" 2>&1); rc=$?
[ "$rc" = 2 ] && [ ! -e "$F/R9" ]; ok "trouble: a file of 65537 bytes refused, nothing made" $?
out=$(rep trouble --file "$D/ok.bin" "exactly the limit" 2>&1); rc=$?
[ "$rc" = 0 ] && [ "$out" = R9 ] && cmp -s "$D/ok.bin" "$F/R9/files/ok.bin"; ok "trouble: a file of 65536 bytes is accepted" $?
out=$(rep trouble --file "$D/five1.rs" --file "$D/five2.rs" --file "$D/five3.rs" --file "$D/five4.rs" --file "$D/five5.rs" "five" 2>&1); rc=$?
[ "$rc" = 2 ] && [ ! -e "$F/R10" ]; ok "trouble: more than 4 files refused, nothing made" $?
out=$(rep trouble --file "$D/dir-a/prog.rs" --file "$D/dir-b/prog.rs" "same name" 2>&1); rc=$?
[ "$rc" = 2 ] && [ ! -e "$F/R10" ]; ok "trouble: two files of the same base name refused, nothing made" $?
out=$(rep trouble --file "$D/nope.rs" "missing" 2>&1); rc=$?
[ "$rc" = 2 ] && [ ! -e "$F/R10" ]; ok "trouble: a file that is not there refused, nothing made" $?
out=$(rep trouble --file "$D/prog.rs" 2>&1); rc=$?
[ "$rc" = 2 ] && [ ! -e "$F/R10" ]; ok "trouble: no text refused" $?
out=$(rep trouble "nothing to play with" 2>&1); rc=$?
[ "$rc" = 0 ] && [ "$out" = R10 ] && ! [ -e "$F/R10/files" ]; ok "trouble: without files, R10 has no files folder" $?
out=$(rep list); contains "$out" 'R8  new  trouble  "the page says bad[31m X"  (about the draw call)' && contains "$out" 'R10  new  trouble  "nothing to play with"'; ok "list: trouble reports, with their about" $?
out=$(rep show R8 2>&1); rc=$?
[ "$rc" = 0 ] && contains "$out" "state: new" && contains "$out" "file: " && contains "$out" "prog.rs" && ! contains "$out" "tape:"; ok "show: the fields, the state, the files; no tape, no picture" $?
out=$(rep play R8 2>&1); rc=$?
[ "$rc" = 2 ] && contains "$out" "nothing to play"; ok "play: a trouble report has nothing to play, exit 2" $?
out=$(rep check R8 2>&1); rc=$?
[ "$rc" = 2 ] && [ ! -f "$F/R8/log.txt" ]; ok "check: the same, nothing logged" $?
out=$(FANG_OWNER=1 rep approve R8 "looks right" 2>&1); rc=$?
out=$(rep fixed R8 --commit abc1234 "the fix" 2>&1); rc=$?
[ "$rc" = 0 ] && contains "$(rep list)" 'R8  fixed  trouble'; ok "approve and fixed work on a trouble report as on the others" $?

# rattlib sessions and reports: a session's crash, new on it, a fail line that comes again or not, again twice
mkdir -p "$F/sessions/S5" "$F/sessions/S6" "$F/sessions/S7"
ratt "$F/sessions/S5/tape" 3 ""; touch -d '10 minutes ago' "$F/sessions/S5/tape"
ratt "$F/sessions/S6/tape" 2 "# end"; touch -d '10 minutes ago' "$F/sessions/S6/tape"
printf '# session 1 program=rc-prog commit=0123456789ab changed=no\nsame state=1\n# end\n' > "$F/sessions/S7/tape"
out=$(rep list); contains "$out" "S5  crashed?  rc-prog  frames=3  (play it: bash tools/report.sh crash S5)" && ! contains "$out" "S6  crashed?"; ok "list: a crashed rattlib session with its program and frames; an ended one not listed" $?
out=$(rep new S5 2 "ball leaves the floor" 2>&1); rc=$?; n=$out
[ "$rc" = 0 ] && grep -qx 'session S5' "$F/$n/report.txt" && grep -qx 'frame 2' "$F/$n/report.txt" && grep -qx 'program rc-prog' "$F/$n/report.txt" && grep -qx 'build commit=0123456789ab changed=no' "$F/$n/report.txt"; ok "new: a rattlib session, the frame up to its ticks, program and build in the report" $?
out=$(rep new S5 4 "too far" 2>&1); rc=$?
[ "$rc" = 2 ] && contains "$out" "1 to 3"; ok "new: a frame past the ticks of a rattlib session refused" $?
out=$(rep new S7 9 "a script with no ticks" 2>&1); rc=$?
[ "$rc" = 0 ]; ok "new: a script without ticks takes any frame from 1 on" $?
ratt "$D/rt.tape" 2 ""; out=$(rep new "$D/rt.tape" 1 "from a rattlib file" 2>&1); rc=$?
[ "$rc" = 0 ] && grep -qx 'session S8' "$F/$out/report.txt" && [ -f "$F/sessions/S8/tape" ]; ok "new: a rattlib tape file copied into a new session" $?
printf '# session 1 size=1x1\ntick 0.1\n' > "$D/noprog.tape"; out=$(rep new "$D/noprog.tape" 1 "no program" 2>&1); rc=$?
[ "$rc" = 2 ]; ok "new: a rattlib session that names no program refused" $?

mkdir -p "$F/R20"; printf '%s\n' "report 1" "text ball leaves the floor" "session S5" "frame 2" "program rc-prog" "build commit=0123456789ab changed=no" 'fail frame=2 check="the ball stays on the floor"' > "$F/R20/report.txt"
printf 'tick 2: ball at 3,4\n' > "$F/R20/look.txt"
printf '%s\n' 'fail frame=2 check="the ball stays on the floor"' > "$D/extra-fail.txt"
out=$(STUB_RC=0 STUB_EXTRA="$D/extra-fail.txt" rep check R20 2>&1); [ "$(tail -n 1 "$F/R20/log.txt")" = "reproduced machine same frames=2" ]; ok "check: a rattlib fail line that comes again: reproduced" $?
out=$(STUB_RC=0 rep check R20 2>&1); [ "$(tail -n 1 "$F/R20/log.txt")" = "not-reproduced machine the check holds now" ]; ok "check: a fail line that does not come again: not-reproduced, the check holds now" $?
out=$(STUB_RC=1 STUB_EXTRA="$D/extra-fail.txt" rep check R20 2>&1); [ "$(tail -n 1 "$F/R20/log.txt")" = "not-reproduced machine diverged frame 2 in chunks; the check fails again" ]; ok "check: a run that differs and still fails the check says so" $?
out=$(STUB_RC=1 rep check R20 2>&1); [ "$(tail -n 1 "$F/R20/log.txt")" = "not-reproduced machine diverged frame 2 in chunks; the check holds" ]; ok "check: a run that differs and no longer fails says the check holds" $?
out=$(rep show R20 2>&1); printf '%s\n' "$out" | grep -qxF '  tick 2: ball at 3,4' && contains "$out" "look:"; ok "show: the look indented after look:" $?

mkdir -p "$F/R21"; printf '%s\n' "report 1" "text again and again" "session S5" "frame 2" > "$F/R21/report.txt"
printf 'note machine again frame=2 commit=0123456 changed=no\nnote machine again frame=2 commit=0123456 changed=no\n' > "$F/R21/log.txt"
out=$(rep list); contains "$out" "R21  new again x2  S5 frame 2"; ok "list: again x2 after the state, from the machine's lines in the log" $?

# the report itself never changes; the commands and their usage
[ "$(cksum < "$F/R1/report.txt")" = "$cksum1" ]; ok "report.txt of R1 unchanged by all of it" $?
out=$(rep folder 2>&1); [ "$out" = "$F" ]; ok "folder: prints the folder" $?
out=$(rep --help 2>&1); rc=$?
[ "$rc" = 0 ] && contains "$out" "report.sh list"; ok "--help: the usage lines, exit 0" $?
# performance logs: two of session S3 (its number was given again), ten seconds of which 7 and 8 are slow
perf_file() {  # FILE SESSION FAST SLOW
  local i ms
  { printf 'perf 1\nsession %s\nbuild commit=0123456789ab changed=no\n' "$2"
    for i in 1 2 3 4 5 6 7 8 9 10; do
      ms=$3; case $i in 7|8) ms=$4 ;; esac
      echo "s clock=$((1766620000 + i)) frame=$((i * 50)) n=50 ms=$ms worst=$ms over33=0 record=5000 present=3000 gpu=8000 g.scene=6000 machine=$((ms * 2)) own=3 hour=19.50 x=-10 y=20 triangles=2000000"
    done; } > "$1"
}
rep perf > /dev/null 2>&1; rc=$?
[ "$rc" = 2 ]; ok "perf: no log yet, exit 2" $?
mkdir -p "$F/perf"; perf_file "$F/perf/P9.txt" S3 10 30; perf_file "$F/perf/P10.txt" S3 12 40; perf_file "$F/perf/P11.txt" S8 11 11
out=$(rep perf S3); rc=$?
[ "$rc" = 0 ] && contains "$out" "/P10.txt" && contains "$out" "10 seconds, 2 of them slow (over 20.0 ms a frame; the median second 12.0 ms, 83 fps)"; ok "perf: the newest log of a session, its slow seconds" $?
printf '%s\n' "$out" | grep -qE '^  frame +12\.0 +40\.0 +\+28\.0$' && printf '%s\n' "$out" | grep -qE '^    everything +24\.0 +80\.0 +\+56\.0$'; ok "perf: usual beside slow, and the machine's load" $?
[ "$(printf '%s\n' "$out" | grep -cE '^[0-9]+:[0-9]+:[0-9]+ ')" = 1 ] && contains "$out" "19:30  -10 20"; ok "perf: slow seconds in a row are one line" $?
out=$(rep perf R2); [ $? = 0 ] && contains "$out" "/P10.txt"; ok "perf: by a report" $?
out=$(rep perf); [ $? = 0 ] && contains "$out" "/P11.txt" && contains "$out" " 0 of them slow"; ok "perf: without a name the newest (P11 after P9), none slow" $?
[ "$(rep perf P9 --all | grep -cE '^[0-9]+:[0-9]+:[0-9]+ ')" = 10 ]; ok "perf --all: every second" $?
[ "$(rep perf list | wc -l)" = 3 ]; ok "perf list" $?
printf 'perf 1\nsession %s]0;x\ns clock=1 ms=%s[31m n=x\n' "$esc" "$esc" > "$F/perf/P12.txt"
out=$(rep perf P12 --all 2>&1); noesc "$out"; ok "perf: a log's control characters do not reach the terminal" $?
rep perf S77 > /dev/null 2>&1; rc=$?
[ "$rc" = 2 ]; ok "perf: a session without a log, exit 2" $?

rep > /dev/null 2>&1; rc=$?
[ "$rc" = 2 ]; ok "no command: exit 2" $?
rep bogus > /dev/null 2>&1; rc=$?
[ "$rc" = 2 ]; ok "unknown command: exit 2" $?

echo "report-tool: $passed passed, $failed failed"
[ "$failed" = 0 ]
