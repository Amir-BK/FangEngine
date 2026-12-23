#!/bin/bash
# Plays a tape of worldvk again, exactly, in a hidden window, and says whether it was the same run (docs/design/feedback.md); or says what is on it.
# A tape is recorded by any session in the window with FANG_TAPE=FILE, for instance   tools\survive.cmd "FANG_TAPE=build\my.tape"
# A rattlib session (first line "# session 1 program=NAME") is a script: it is run again with build/NAME.exe, or build/NAME-rustc on Linux.
# Usage (Git Bash; plays with build/worldvk.exe. Through tools/wsl.sh: with build/worldvk-rustc):
#   bash tools/tape.sh show FILE                        the build, the switches, how long, what was typed, whether it was cut off
#   bash tools/tape.sh play FILE [options]              prints the state at the end and "same" or "different"; exit status 0, 1, or 2 (cannot play);
#                                                       of a session that crashed: 3 (it died in the same frame again) or 4 (somewhere else)
#     --frame N         stop after frame N              --picture OUT.png  the picture of the last frame (Git Bash only: needs node)
#     --full            draw every frame (without it only the last ones are drawn, which is faster; the birds and a few pixels far away may then be others)
# Takes from the tape only the switches listed in world/worldvk/src/tape.rs, and nothing it plays is written anywhere: a tape may be someone else's.
[ "$1" = "--help" ] && { sed -n '2,11p' "$0"; exit 0; }
[ $# -ge 2 ] || { sed -n '5,10p' "$0" >&2; exit 2; }
cmd=$1; f=$2; shift 2
clean() { tr -cd '[:print:]\n'; }   # nothing on a tape reaches the terminal as a control character
# paths as the program wants them: a Windows program under Git Bash gets Windows' own
own() { if [ "$(uname)" = Linux ]; then echo "$1"; else cygpath -m "$1"; fi; }
[ -f "$f" ] || { echo "tape.sh: no such file: $f" >&2; exit 2; }
f=$(cd "$(dirname "$f")" && pwd)/$(basename "$f")
start=$PWD
cd "$(dirname "$0")/.."

# a rattlib session (docs/design/feedback.md, step 3): shows it, or plays it with its program and exits
rattlib() {
  local first name there ticks last bin work c a rc n k fk hit here stamp frame pic=
  first=$(head -n 1 "$f" | tr -d '\r')
  [[ $first =~ (^|[[:space:]])program=([^[:space:]]*) ]] && name=${BASH_REMATCH[2]}
  [[ $first =~ (commit=[^[:space:]]+[[:space:]]+changed=[^[:space:]]+) ]] && there=${BASH_REMATCH[1]}
  ticks=$(grep -cE '^tick([[:space:]]|$)' "$f")
  last=$(tail -n 1 "$f" | tr -d '\r')
  if [ "$cmd" = show ]; then
    {
      echo "${first#\# }"
      if [ "$ticks" = 0 ]; then echo script; else echo "frames $ticks"; fi
      if [ "$last" = "# end" ]; then echo ended
      elif [[ $last =~ ^#\ died\ frame=([0-9]+)$ ]]; then echo "died frame=${BASH_REMATCH[1]}"
      else echo "cut off (no end)"; fi
    } | clean
    exit 0
  fi
  [ "$cmd" = play ] || { echo "tape.sh: $cmd? show or play" >&2; exit 2; }
  while [ $# -gt 0 ]; do
    case $1 in
      --frame) [ $# -ge 2 ] || { echo "tape.sh: --frame needs a value" >&2; exit 2; }; frame=$2; shift ;;
      --picture) [ $# -ge 2 ] || { echo "tape.sh: --picture needs a value" >&2; exit 2; }
        case $2 in /*|[A-Za-z]:*) pic=$2 ;; *) pic=$start/$2 ;; esac; shift ;;
      --full) ;;   # every frame is drawn anyway: a script has no pictures but its shot steps
      *) echo "tape.sh: $1? (--help)" >&2; exit 2 ;;
    esac
    shift
  done
  # a tape writes nothing; a shot step would write a picture, so it is not played at all
  # (whatever stands before the word: a program takes more for a blank than grep does)
  LC_ALL=C grep -aqE '^[^A-Za-z0-9#]*shot' "$f" && { echo "tape.sh: the session has a shot step, which is not played" >&2; exit 2; }
  [[ $name =~ ^[A-Za-z0-9_-]+$ ]] || { echo "tape.sh: the first line names no program (program=NAME: letters, digits, _ and -)" >&2; exit 2; }
  if [ "${frame+set}" = set ]; then
    [[ $frame =~ ^[0-9]+$ ]] || { echo "tape.sh: --frame $frame: a number of frames" >&2; exit 2; }
    [ "$ticks" = 0 ] || [ "$frame" -le "$ticks" ] || { echo "tape.sh: the session has only $ticks frames, not $frame" >&2; exit 2; }
  fi
  # the program is built beside the checkout's build folder; its name is checked above, and nothing is taken from the file
  if [ -n "${BIN:-}" ]; then bin=$BIN
  elif [ "$(uname)" = Linux ]; then bin=./build/$name-rustc
  else bin=./build/$name.exe; fi
  [ -f "$bin" ] || {
    if [ "$(uname)" = Linux ]; then echo "tape.sh: no program $bin: build it with   EXAMPLES=$name bash tools/build-rattlib.sh"
    else echo "tape.sh: no program $bin: build it with   bash tools/wsl.sh TARGET=$name tools/build-vk-win.sh"; fi >&2
    exit 2
  }
  for v in $(compgen -e FANG_); do unset "$v"; done   # the caller's switches; FANG_REPORT too: a replay files no report
  work=$(mktemp -d "${TMPDIR:-/tmp}/tape.XXXXXX"); trap 'rm -rf "$work"' EXIT
  a=(--run "$(own "$f")")
  [ "${frame+set}" = set ] && a+=(--until "$frame")
  [ -n "$pic" ] && a+=(--shot "$(own "$work/p.png")")
  "$bin" "${a[@]}" > "$work/log" 2>&1; rc=$?
  [ -n "$pic" ] && [ -f "$work/p.png" ] && mv "$work/p.png" "$pic" && echo "picture $pic" | clean
  # one cleaned copy of the log: everything below reads only that, so a CR of Windows does not hide a word
  c=$work/log.txt; clean < "$work/log" > "$c"
  cat "$c"
  stamp=build/$name.build; [ "$(uname)" = Linux ] && stamp=build/$name-rustc.build
  [ -n "${BIN:-}" ] && stamp=$BIN.build
  here=$(head -n 1 "$stamp" 2> /dev/null | tr -d '\r')
  [ "$here" = "$there" ] || echo "note: recorded with ${there:-unknown}, played with ${here:-unknown}" | clean
  if grep -qE '^died frame=[0-9]' "$c"; then
    k=$(sed -n 's/^died frame=\([0-9][0-9]*\).*/\1/p' "$c" | tail -n 1); k=$((10#$k))
    fk=; [[ $last =~ ^#\ died\ frame=([0-9]+)$ ]] && fk=${BASH_REMATCH[1]}
    hit=
    # the session's own end says where it died, or it has no end and died at its last tick
    if [ -n "$fk" ]; then [ "$((10#$fk))" = "$k" ] && hit=1
    elif [ "$last" != "# end" ] && [ "$ticks" = "$k" ]; then hit=1; fi
    if [ -n "$hit" ]; then echo "died in the frame the session did not finish"; exit 3; fi
    echo "died elsewhere"; exit 4
  fi
  n=$(sed -n 's/^done frames=\([0-9][0-9]*\).*/\1/p' "$c" | tail -n 1)
  if [ -z "$n" ]; then
    [ "$rc" = 2 ] && exit 2
    echo "died without saying where"; exit 4
  fi
  if grep -qE '^fail frame=[0-9]+ line=[0-9]+ same:' "$c"; then echo different; exit 1; fi
  # a same step counts when it comes at or before the last frame played (a script without ticks has all of them at 0)
  if awk -v end="$n" '/^tick([ \t\r]|$)/ { t++ } /^same / && t <= end { f = 1 } END { exit !f }' "$f"; then
    echo "same frames=$n"
  else echo "played frames=$n"; fi
  exit 0
}
case $(head -n 1 "$f" | tr -d '\r') in "# session 1 "*) rattlib "$@" ;; esac

[ "$(head -1 "$f")" = "tape 1" ] || { echo "tape.sh: not a tape of version 1: $f" >&2; exit 2; }

if [ "$cmd" = show ]; then
  {
    sed -n '2,/^go$/p' "$f" | grep -v '^go$'
    awk '/^f/ { n++; for (i = 2; i <= NF; i++) { split($i, a, "="); if (a[1] == "s") print "size " a[2] " from frame " n - 1 } }
         /^y / { typed = typed $2 }
         /^end / { whole = 1 } END { print "frames " n; print whole ? "ended" : "cut off (no end)"; if (typed != "") print "typed-hex " typed }' "$f" |
    while IFS= read -r l; do
      case "$l" in
        "typed-hex "*) x=$(echo "${l#typed-hex }" | tr -cd '0-9a-f' | sed 's/../\\x&/g'); printf 'typed %s\n' "$(printf '%b' "$x" | tr '\n' '|')" ;;
        *) echo "$l" ;;
      esac
    done
  } | clean
  exit 0
fi
[ "$cmd" = play ] || { echo "tape.sh: $cmd? show or play" >&2; exit 2; }

frame=""; picture=""; fast=1; clip=""
while [ $# -gt 0 ]; do
  case $1 in
    --frame) frame=$2; shift ;;
    --picture) case "$2" in /*|[A-Za-z]:*) picture=$2 ;; *) picture=$start/$2 ;; esac; shift ;;
    --full) fast=0 ;;
    --clip) clip=$2; clipto=$3; shift 2   # for tools/feedback/frames.py: LAST,STEP FOLDER: the last frames as FOLDER/NUMBER.ppm
      [[ $clip =~ ^[0-9]+,[0-9]+$ ]] && [ -d "$clipto" ] || { echo "tape.sh: --clip LAST,STEP FOLDER" >&2; exit 2; } ;;
    *) echo "tape.sh: $1? (--help)" >&2; exit 2 ;;
  esac
  shift
done
case "$frame" in *[!0-9]*) echo "tape.sh: --frame $frame: a number of frames" >&2; exit 2 ;; esac
n=$(grep -c '^f' "$f")
[ "${frame:-0}" -le "$n" ] || { echo "tape.sh: the tape has only $n frames, not $frame" >&2; exit 2; }

for v in $(compgen -e FANG_); do unset "$v"; done   # the caller's switches are not the tape's
work=$(mktemp -d "${TMPDIR:-/tmp}/tape.XXXXXX"); trap 'rm -rf "$work"' EXIT
known=" $(sed -n '/pub const SWITCHES/,/^];/p' world/worldvk/src/tape.rs | grep -oE 'FANG_[A-Z0-9_]+' | tr '\n' ' ') "
e=(); size=""
while IFS= read -r l; do
  l=${l%$'\r'}
  case "$l" in
    go) break ;;
    "set "*) n=${l#set }; n=${n%%=*}
      case "$known" in *" $n "*) e+=("${l#set }") ;; *) echo "tape.sh: the tape sets $n, which is not a switch of tapes: left out" | clean >&2 ;; esac ;;
    "edits "*) : > "$work/edits.txt"; edits=1 ;;
    "| "*|"|") l=${l#|}; echo "${l# }" >> "$work/edits.txt" ;;
  esac
done < "$f"
# the frame has one size in a replay: the one the window had at its end
size=$(awk -v end="${frame:-0}" '/^f/ { for (i = 2; i <= NF; i++) if ($i ~ /^s=[0-9]+x[0-9]+$/) s = substr($i, 3); if (++n == end) exit } END { print s }' "$f")
e+=(FANG_TAPE_FAST=$fast FANG_VK_VSYNC=0 "FANG_VK_SIZE=${size:-1280x720}")
[ -n "$frame" ] && e+=(FANG_VK_FRAMES=$frame)
e+=("FANG_TAPE_PLAY=$(own "$f")")
[ -n "$edits" ] && e+=("FANG_EDITS=$(own "$work/edits.txt")")
[ -n "$picture$clip" ] && e+=("FANG_VK_CAPTURE=$(own "$work/p.ppm")")
[ -n "$clip" ] && e+=("FANG_VK_CAPTURE_LAST=$clip")
if [ "$(uname)" = Linux ]; then
  BIN=${BIN:-build/worldvk-rustc} bash tools/run-worldvk.sh --gpu --headless "${e[@]}" > "$work/log" 2>&1
else
  env "${e[@]}" FANG_VK_HEADLESS=1 "${BIN:-./build/worldvk.exe}" --window > "$work/log" 2>&1
fi
rc=$?
if [ -n "$clip" ]; then
  for p in "$work"/p.ppm.*.ppm; do [ -f "$p" ] && q=${p#"$work"/p.ppm.} && mv "$p" "$clipto/$q"; done
  [ -f "$work/p.ppm" ] && mv "$work/p.ppm" "$clipto/$(printf %06d "${frame:-$(grep -c '^f' "$f")}").ppm"   # a build that knows no --clip
fi
stamp=build/worldvk.build; [ "$(uname)" = Linux ] && stamp=build/worldvk-rustc.build
[ -n "${BIN:-}" ] && stamp=$BIN.build
here=$(cat "$stamp" 2> /dev/null); there=$(sed -n 's/^build //p;/^go$/q' "$f" | head -1)
[ "$here" = "$there" ] || echo "note: recorded with $there, played with ${here:-unknown}" | clean
grep -a 'tape: ' "$work/log" | sed 's/^worldvk: tape: //' | clean
if ! grep -aq 'tape: \(same\|different\) ' "$work/log"; then
  [ $rc = 2 ] && exit 2
  grep -av 'tape: ' "$work/log" | tail -5 | clean
  grep -aq 'tape: playing' "$work/log" || exit 2   # it never got to the tape
  grep -aqE '^memory allocation of [0-9]+ bytes failed' "$work/log" && { echo "cannot play: the machine is out of memory"; exit 2; }
  if grep -aq 'tape: at frame=.* did not finish' "$work/log" && ! grep -aq 'tape: diverged' "$work/log"; then
    echo "died in the frame the session did not finish"; exit 3
  fi
  echo "died before the end of the tape, where the session did not"; exit 4
fi
if [ -n "$picture" ] && [ -f "$work/p.ppm" ]; then
  node bridge/ppm2png.mjs "$(own "$work/p.ppm")" "$(own "$picture")" && echo "picture $picture"
fi
exit $rc
