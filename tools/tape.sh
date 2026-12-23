#!/bin/bash
# Plays a tape of worldvk again, exactly, in a hidden window, and says whether it was the same run (docs/design/feedback.md); or says what is on it.
# A tape is recorded by any session in the window with FANG_TAPE=FILE, for instance   tools\survive.cmd "FANG_TAPE=build\my.tape"
# Usage (Git Bash; plays with build/worldvk.exe. Through tools/wsl.sh: with build/worldvk-rustc):
#   bash tools/tape.sh show FILE                        the build, the switches, how long, what was typed, whether it was cut off
#   bash tools/tape.sh play FILE [options]              prints the state at the end and "same" or "different"; exit status 0, 1, or 2 (cannot play);
#                                                       of a session that crashed: 3 (it died in the same frame again) or 4 (somewhere else)
#     --frame N         stop after frame N              --picture OUT.png  the picture of the last frame (Git Bash only: needs node)
#     --full            draw every frame (without it only the last ones are drawn, which is faster; the birds and a few pixels far away may then be others)
# Takes from the tape only the switches listed in world/worldvk/src/tape.rs, and nothing it plays is written anywhere: a tape may be someone else's.
[ "$1" = "--help" ] && { sed -n '2,11p' "$0"; exit 0; }
[ $# -ge 2 ] || { sed -n '4,10p' "$0" >&2; exit 2; }
cmd=$1; f=$2; shift 2
clean() { tr -cd '[:print:]\n'; }   # nothing on a tape reaches the terminal as a control character
[ -f "$f" ] || { echo "tape.sh: no such file: $f" >&2; exit 2; }
f=$(cd "$(dirname "$f")" && pwd)/$(basename "$f")
start=$PWD
cd "$(dirname "$0")/.."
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

frame=""; picture=""; fast=1
while [ $# -gt 0 ]; do
  case $1 in
    --frame) frame=$2; shift ;;
    --picture) case "$2" in /*|[A-Za-z]:*) picture=$2 ;; *) picture=$start/$2 ;; esac; shift ;;
    --full) fast=0 ;;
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
# paths as the program wants them: a Windows program under Git Bash gets Windows' own
own() { if [ "$(uname)" = Linux ]; then echo "$1"; else cygpath -m "$1"; fi; }
e+=("FANG_TAPE_PLAY=$(own "$f")")
[ -n "$edits" ] && e+=("FANG_EDITS=$(own "$work/edits.txt")")
[ -n "$picture" ] && e+=("FANG_VK_CAPTURE=$(own "$work/p.ppm")")
if [ "$(uname)" = Linux ]; then
  BIN=${BIN:-build/worldvk-rustc} bash tools/run-worldvk.sh --gpu --headless "${e[@]}" > "$work/log" 2>&1
else
  env "${e[@]}" FANG_VK_HEADLESS=1 "${BIN:-./build/worldvk.exe}" --window > "$work/log" 2>&1
fi
rc=$?
stamp=build/worldvk.build; [ "$(uname)" = Linux ] && stamp=build/worldvk-rustc.build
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
