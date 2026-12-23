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

# the report itself never changes; the commands and their usage
[ "$(cksum < "$F/R1/report.txt")" = "$cksum1" ]; ok "report.txt of R1 unchanged by all of it" $?
out=$(rep folder 2>&1); [ "$out" = "$F" ]; ok "folder: prints the folder" $?
out=$(rep --help 2>&1); rc=$?
[ "$rc" = 0 ] && contains "$out" "report.sh list"; ok "--help: the usage lines, exit 0" $?
rep > /dev/null 2>&1; rc=$?
[ "$rc" = 2 ]; ok "no command: exit 2" $?
rep bogus > /dev/null 2>&1; rc=$?
[ "$rc" = 2 ]; ok "unknown command: exit 2" $?

echo "report-tool: $passed passed, $failed failed"
[ "$failed" = 0 ]
