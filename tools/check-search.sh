#!/bin/bash
# Checks `report.sh search`, `shorten` and the pictures of `clip` (docs/design/feedback.md, step 4) on a history made for it: a copy of this repository in a scratch folder
# gets a small rattlib game and a dozen commits, one of which, on a merged branch, lets it leave its screen, and one kills it.
# Usage (Linux; from Git Bash: bash tools/wsl.sh tools/check-search.sh)     about 30 s; nothing in this checkout or its git is touched
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.." || exit 1
HERE=$PWD
T=$(mktemp -d /tmp/check-search.XXXXXX); trap 'rm -rf "$T"' EXIT
export XDG_CACHE_HOME=$T/cache FANG_REPORTS=$T/reports GIT_CONFIG_COUNT=2 GIT_CONFIG_KEY_0=safe.directory GIT_CONFIG_VALUE_0='*' GIT_CONFIG_KEY_1=init.defaultBranch GIT_CONFIG_VALUE_1=main
export GIT_AUTHOR_NAME=check GIT_AUTHOR_EMAIL=check@localhost GIT_COMMITTER_NAME=check GIT_COMMITTER_EMAIL=check@localhost
failed=0
verdict() { if [ "$1" = 0 ]; then echo "PASS search: $2"; else echo "FAIL search: $2"; [ -n "$3" ] && sed 's/^/    | /' "$3" | tail -25; failed=1; fi; }
# the sources as they are here, committed or not, as the first commit
mkdir "$T/repo"; tar -c fang fangvk fangsound fangsynth fangecho fangnet rattlib rattlib-vk world examples sounds tools .gitignore .gitattributes 2> /dev/null | tar -x -C "$T/repo"
cd "$T/repo" || exit 1
git init -q .; git add -A > /dev/null 2>&1; git commit -qm "the engine"
# game WALL LINE: the game; WALL holds the runner in, LINE is anything more
game() {
  mkdir -p examples/pebble/src
  cat > examples/pebble/src/main.rs <<R
use rattlib::{App, Color, Key};

fn main() {
    let mut app = App::new("pebble", 160, 120);
    let (mut x, mut y) = (0, 60);
    while app.next() {
        x += if app.down(Key::Right) { 2 } else { 0 };
        y += app.mouse_dy() as i32;
        $2
        $1
        app.clear(Color::BLACK);
        app.name("pebble").rect(x, y, 8, 8, Color::RED);
        app.state_i("x", x);
        $CHECK
    }
}
R
}
CHECK='app.check(x <= 100, "it stays inside");'
WALL='x = x.min(100);'
JUMP='if !app.down(Key::Space) { x = x.min(100); }'
c() { git add -A; git commit -qm "$1"; git rev-parse HEAD; }
game "$WALL" ""; new=$(c "pebble: a game")
echo page > page.md; c "a page" > /dev/null
git checkout -q -b jump
game "$WALL" "// jumping"; c "jump: a note" > /dev/null
game "$JUMP" "// jumping"; bad=$(c "jump: over the wall")
game "$JUMP" "// jumping is fun"; c "jump: another note" > /dev/null
git checkout -q main
game "$WALL" "let it be broken"; c "does not compile" > /dev/null
game "$WALL" "y += 0;"; c "compiles again" > /dev/null
git merge -q --no-commit jump > /dev/null 2>&1; game "$JUMP" "y += 0; // jumping is fun"; merge=$(c "Merge jump")
echo more >> page.md; c "a page again" > /dev/null
game "$JUMP" "if app.pressed(Key::Enter) \&\& x > 50 { let v: Vec<i32> = Vec::new(); y = v[x as usize]; }"
sed -i 's/\\&/\&/g' examples/pebble/src/main.rs; dies=$(c "Enter kills it")
game "$JUMP" "y += 1 - 1;"; late=$(c "Enter does not kill it")
game "$WALL" "y += 1 - 1;"; fix=$(c "the wall holds")
echo last >> page.md; c "a last page" > /dev/null
# merges that are hard to read. `was`: the side branch never had the fault and adds a second wall while main loses the first
git checkout -q -b was "$new"; git checkout -q -b was-side
game "$WALL" "// a note"; c "side: a note" > /dev/null
game "$WALL" "// a note"; echo '// x = x.min(100) as well' >> examples/pebble/src/main.rs; c "side: a second wall" > /dev/null
git checkout -q was; game "$JUMP" ""; lost=$(c "the wall is lost")
git merge -q --no-commit was-side > /dev/null 2>&1; game "$WALL" "// a note"; took=$(c "Merge was-side")
# `mute`: the side breaks it, its end does not build, and the merge does
git checkout -q -b mute "$new"; git checkout -q -b mute-side
game "$JUMP" ""; c "side: over the wall" > /dev/null
game "$JUMP" "let it be broken"; c "side: does not build" > /dev/null
git checkout -q mute; echo mute > mute.md; c "a page for mute" > /dev/null
git merge -q --no-commit mute-side > /dev/null 2>&1; game "$JUMP" "// built"; mute=$(c "Merge mute-side")
# `young`: the check is younger than what it finds
git checkout -q -b young "$new"
CHECK= game "$WALL" ""; c "no check" > /dev/null
CHECK= game "$JUMP" ""; c "over the wall, and nobody looks" > /dev/null
game "$JUMP" ""; young=$(c "somebody looks")
git checkout -q main
rm -rf build
mkdir -p "$T/cache/fang/programs"; ln -s /nowhere "$T/cache/fang/programs/part.gone"   # what another run has just taken away
# sessions as a window writes them, with much that does not matter
mkdir -p "$FANG_REPORTS/sessions/S1" "$FANG_REPORTS/sessions/S2" "$FANG_REPORTS/R1" "$FANG_REPORTS/R2" "$FANG_REPORTS/R3"
session() { # COMMIT FRAMES END: LAST decides what happens in the last frame
  echo "# session 1 program=pebble size=160x120 commit=${1:0:12} changed=no"
  awk -v n="$2" -v last="$3" 'BEGIN { for (i = 1; i <= n; i++) { k = i % 7 < 5 ? "right" : (i % 3 ? "up" : ""); if (i == n) k = last; if (i % 11 == 0) k = k (k == "" ? "" : "+") "ctrl"
    print "tick 0.0" 100 + (i * 37) % 90 (k == "" ? "" : " " k) (i % 5 == 0 ? " mouse=3," (i % 2 ? 1 : -1) : "") (i % 50 == 0 ? " wheel=1" : ""); if (i % 60 == 0) print "same state=0 random=0 draw=0" } }'
}
{ session "$late" 400 right+space; echo "# end"; } > "$FANG_REPORTS/sessions/S1/tape"
printf 'report 1\ntext a check failed\nprogram pebble\nsession S1\nframe 400\nbuild commit=%s changed=no\nfailed check="it stays inside"\nfail frame=400 check="it stays inside"\n' "${late:0:12}" > "$FANG_REPORTS/R1/report.txt"
for x in "4 $lost" "5 $mute" "6 $young"; do   # the first one's session and report on other builds
  mkdir -p "$FANG_REPORTS/sessions/S${x%% *}" "$FANG_REPORTS/R${x%% *}"
  { session "${x#* }" 100 right+space; echo "# end"; } > "$FANG_REPORTS/sessions/S${x%% *}/tape"
  sed "s/^session .*/session S${x%% *}/; s/^frame .*/frame 100/; s/^build .*/build commit=${x#* } changed=no/" "$FANG_REPORTS/R1/report.txt" > "$FANG_REPORTS/R${x%% *}/report.txt"
done
{ session "$dies" 300 enter; echo "# died frame=300"; } > "$FANG_REPORTS/sessions/S2/tape"
printf 'report 1\ntext $(touch %s/ran) `touch %s/ran`\nprogram pebble\nsession S1\nframe 400\nbuild commit=%s changed=no\n' "$T" "$T" "${late:0:12}" > "$FANG_REPORTS/R2/report.txt"
r() { local o=$1; shift; bash tools/report.sh "$@" > "$T/$o" 2>&1; echo $? > "$T/$o.rc"; }
is() { [ "$(cat "$T/$1.rc")" = "$2" ] && grep -qE -- "$3" "$T/$1"; }
at() { git log -1 --format=%h "$1"; }
r one search R1
is one 0 "^found $(at "$bad") .*jump: over the wall$" && grep -q "it came with the merge $(at "$merge")" "$T/one"; verdict $? "the commit on a merged branch that broke a check" "$T/one"
grep -q 'cannot say .*does not compile' "$T/one" && ! grep -q 'might be as well' "$T/one"; grep -qx "note machine broken-by commit=$(at "$bad")" "$FANG_REPORTS/R1/log.txt"; verdict $? "the report's log has it" "$FANG_REPORTS/R1/log.txt"
( r two search R1 --fixed ) & ( r three search S2 ) & ( r four search R1 --from "$bad" ) & ( r five search R1 --to "$new" ) & ( r six search R2 --says 'see .*name=pebble .*screen=10[2-9],' ) & ( r seven search R2 ) &
( r eight search R1 --ask '"$PROGRAM" --run "$SESSION" | grep -q "state .*x=102" && exit 1; exit 0' ) &
wait
is two 0 "^found $(at "$fix") .*the wall holds$"; verdict $? "--fixed: the commit after which it is gone" "$T/two"
is three 0 "^found $(at "$dies") .*Enter kills it$"; verdict $? "the commit since which a session dies" "$T/three"
is four 1 '^not found: it is there already in the oldest'; verdict $? "a fault that was there from the start is said to be that" "$T/four"
is eight 0 "^found $(at "$bad") "; verdict $? "--ask: a command's answer" "$T/eight"
is five 1 '^not found: it is not there in'; verdict $? "one that is not there at the end, too" "$T/five"
is six 0 "^found $(at "$bad") "; verdict $? "--says: what the replay says" "$T/six"
is seven 2 'what is to be looked for'; verdict $? "without a question it asks for one" "$T/seven"
( r hard1 search R4 --fixed --to "$took" ) & ( r hard2 search R5 ) & ( r hard3 search R6 ) & wait
is hard1 0 "^found $(at "$took") " && grep -q '^unsure: a merge: .*since before it branched off' "$T/hard1" && grep -qx "note machine maybe-gone-with commit=$(at "$took")" "$FANG_REPORTS/R4/log.txt"; verdict $? "a side that never had the fault: no commit of it is blamed, and the log says maybe" "$T/hard1"
is hard2 0 "^found $(at "$mute") " && grep -q '^unsure: a merge, and the side that ends with .* cannot say: it may be any of its 2 commits' "$T/hard2"; verdict $? "a side that does not build may be the one" "$T/hard2"
is hard3 1 'it is there already in the oldest commit asked, .*somebody looks; the one before cannot say: it has no check "it stays inside"'; verdict $? "the commit that added the check is not blamed for what it finds" "$T/hard3"
( r short1 shorten R1 ) & ( r short2 shorten S2 ) & ( r short3 shorten R1 --on "$fix" ) & wait
body() { grep -v '^#' "$1" | tr '\n' ';'; }
is short1 0 'played once more: fail frame=51 ' && [ "$(body "$FANG_REPORTS/R1/short.txt")" = "right 50;right+space 1;" ]; verdict $? "400 frames shortened to the 51 that matter, as a script to read ($(body "$FANG_REPORTS/R1/short.txt" 2> /dev/null))" "$T/short1"
[ "$(cat "$T/short2.rc")" = 0 ] && [ "$(body build/feedback/S2.short.txt)" = "right 26;enter 1;" ]; verdict $? "a death, at the same line ($(body build/feedback/S2.short.txt 2> /dev/null))" "$T/short2"
is short3 1 'it is not there on this build'; verdict $? "nothing to shorten where it is not there" "$T/short3"
printf '# session 1 program=pebble size=160x120 commit=%s changed=no\nup 20\nright 30\nup 10\nexpect x 50\n# end\n' "$new" > "$T/coins.txt"
r short4 shorten "$T/coins.txt" --key 'expect="x 50"'
[ "$(cat "$T/short4.rc")" = 0 ] && [ "$(body build/feedback/coins.txt.short.txt)" = "right 30;expect x 50;" ]; verdict $? "an expect that fails without doing anything keeps the value it got ($(body build/feedback/coins.txt.short.txt 2> /dev/null))" "$T/short4"
printf '# session 1 program=pebble size=160x120 commit=%s changed=no\nright 5\nwait 1000000000\nexpect x 50\n# end\n' "$new" > "$T/long.txt"
printf '%s\0' "$T/long.txt" "$T/clip3" --after "$fix" > "$T/words"
bash tools/feedback/run.sh frames "$T/words" > "$T/long" 2>&1; [ $? = 2 ] && grep -q 'longer than 400000 frames' "$T/long"; verdict $? "a session of a billion frames is refused" "$T/long"
n=0; for blank in '\f' '\v' '\302\240' '\342\200\203'; do
  printf "# session 1 program=pebble size=160x120 commit=$new changed=no\\nright 5\\n${blank}shot $T/shot.png\\n# end\\n" > "$T/shot.txt"
  bash tools/tape.sh play "$T/shot.txt" > "$T/shot.out" 2>&1; [ $? = 2 ] && grep -q 'has a shot step' "$T/shot.out" && n=$((n + 1))
done; [ $n = 4 ] && [ ! -e "$T/shot.png" ]; verdict $? "a session that hides a shot step behind an odd blank is not played" "$T/shot.out"
# time and stopping
python3 -B - > "$T/limits" 2>&1 <<'P'
import signal, subprocess, sys, threading, time
sys.path.insert(0, "tools/feedback")
import session as s
t = time.time(); r = s.run_it(["bash", "-c", "echo on; sleep 71 & wait"], 1)
assert r == (None, "on\n") and time.time() - t < 5, r
signal.signal(signal.SIGTERM, s.on_stop)
threading.Thread(target=lambda: s.run_it(["bash", "-c", "sleep 72 & wait"])).start(); time.sleep(0.5)
try:
    signal.raise_signal(signal.SIGTERM); time.sleep(1); print("went on")
except KeyboardInterrupt:
    pass
time.sleep(0.5)
assert subprocess.run(["pgrep", "-fx", "sleep 7[12]"]).returncode == 1, "still running"
print("fine")
P
grep -qx fine "$T/limits" && ! grep -q 'went on' "$T/limits"; verdict $? "what takes too long is ended, and nothing runs on when it is stopped" "$T/limits"
# the pictures of a clip (they are joined where node is: tools/check-clip.sh)
mkdir -p build; printf '%s\0' "$FANG_REPORTS/sessions/S1/tape" "$T/clip" --after "$fix" --frame 400 > "$T/words"
bash tools/feedback/run.sh frames "$T/words" > "$T/nine" 2>&1; [ $? = 0 ] && [ "$(ls "$T/clip/before" | wc -l) $(ls "$T/clip/after" | wc -l)" = "30 30" ] && ! cmp -s "$T/clip/before/000400.png" "$T/clip/after/000400.png"; verdict $? "the last two seconds on both builds" "$T/nine"
printf '%s\0' "$FANG_REPORTS/sessions/S2/tape" "$T/clip2" --after "$late" --frame 300 > "$T/words"
bash tools/feedback/run.sh frames "$T/words" > "$T/ten" 2>&1; [ $? = 0 ] && grep -q '^before .*: 29 pictures; it ended before frame 300$' "$T/ten" && [ -s "$T/clip2/after/000300.png" ]; verdict $? "a side that dies has fewer pictures, and it is said" "$T/ten"
[ ! -e "$T/ran" ] && [ -z "$(ls build/feedback | grep work)" ]; verdict $? "nothing that a report says is run, and no work folder stays"
[ -z "$(git status --short)" ] && [ "$(git worktree list | wc -l)" = 1 ]; verdict $? "the checkout and its git are as they were"
exit $failed
