#!/bin/bash
# Reads, replays and tracks the reports filed from inside the game (docs/design/feedback.md, step 2). The folder is $FANG_REPORTS, else
# FangReports in the user's home. The owner's decisions (approve, decline, seen) need FANG_OWNER=1, which an agent never sets by itself.
# Usage (Git Bash or Linux; ID is R3, r3 or 3):
#   bash tools/report.sh list [--all]                       one line a report, newest last; then the crashed sessions
#   bash tools/report.sh show ID                            the report, its state and log, the picture and the tape
#   bash tools/report.sh play ID [--frame N] [--picture OUT.png] [--full]   plays the tape to the report's frame
#   bash tools/report.sh check ID                           plays to the frame; logs reproduced or not-reproduced (machine)
#   bash tools/report.sh crash S12                          plays a session's tape to its end; 3: it died in the same frame again
#   bash tools/report.sh note ID TEXT...                    a line of text, no state
#   bash tools/report.sh fixed ID --commit SHA [NOTE...]    only from the state approved
#   bash tools/report.sh approve|decline|seen ID [NOTE]     the owner's decisions (FANG_OWNER=1)
#   bash tools/report.sh new SESSION_OR_TAPE FRAME TEXT...  files a report on a session (S12) or on a tape file
#   bash tools/report.sh folder                             prints the folder
# Exit: 0 done; 1 refused; 2 cannot run (bad use or a bad value). play, check and crash pass tape.sh's status on.
[ "${1:-}" = --help ] && { sed -n '2,/^# Exit/p' "$0"; exit 0; }
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TAPE=${TAPE_SH:-$ROOT/tools/tape.sh}
if [ -n "$FANG_REPORTS" ]; then F=$FANG_REPORTS
elif [ -n "$USERPROFILE" ] && command -v cygpath > /dev/null; then F=$(cygpath -u "$USERPROFILE")/FangReports
else F=$HOME/FangReports; fi
case $F in /*|[A-Za-z]:*) ;; *) F=$PWD/$F ;; esac
own() { if [ "$(uname)" = Linux ]; then echo "$1"; else cygpath -m "$1"; fi; }
out() { tr -cd '[:print:]\n'; }   # nothing from a report or a tape reaches the terminal as a control character
say() { printf '%s\n' "$*" | out; }
die() { printf 'report.sh: %s\n' "$*" | out >&2; exit 2; }
refuse() { printf 'report.sh: %s\n' "$*" | out >&2; exit 1; }
clean() { printf '%s' "$*" | LC_ALL=C tr -cd '[:print:]' | cut -c1-300; }   # one line, printable, at most 300
who() { local w; w=$(printf '%s' "${FANG_WHO:-agent}" | LC_ALL=C tr -cd 'A-Za-z0-9_-'); printf '%s' "${w:-agent}"; }
addlog() { printf '%s\n' "$*" | sed 's/ *$//' | out >> "$D/log.txt"; }

load() {  # N and D: the report named by $1
  local n=${1#[Rr]}
  [[ $n =~ ^[0-9]+$ ]] || die "not a report id: $1 (R3, r3 or 3)"
  N=$((10#$n)); D=$F/R$N
  [ -f "$D/report.txt" ] || die "no report R$N in $F"
}
field() { sed -n "s/^$1 //p" "$D/report.txt" | head -n 1 | tr -d '\r'; }
fields() {  # SESSION and FRAME of the report, checked before anything uses them
  SESSION=$(field session); FRAME=$(field frame)
  [[ $SESSION =~ ^S[0-9]+$ ]] || die "R$N: bad session value"
  [[ $FRAME =~ ^[0-9]+$ ]] || die "R$N: bad frame value"
}
state() {  # STATE: the state on the last line of log.txt that has one
  local l w; STATE=new
  [ -f "$D/log.txt" ] || return 0
  while IFS= read -r l; do
    w=${l%% *}
    case $w in reproduced|not-reproduced|approved|declined|fixed|seen) STATE=$w ;; esac
  done < "$D/log.txt"
}
tape_of() {  # TAPEF: the tape of session $1
  [[ $1 =~ ^S[0-9]+$ ]] || die "bad session value"
  TAPEF=$F/sessions/$1/tape
  [ -f "$TAPEF" ] || die "no tape for $1"
}
run() {  # tape.sh with $@, its output printable; RC is its status
  RUN_OUT=$("$TAPE" "$@" 2>&1); RC=$?
  [ -n "$RUN_OUT" ] && printf '%s\n' "$RUN_OUT" | out
  return 0
}
take() {  # makes $1/$2<n> with the next free number (plain mkdir); NUM is n
  local d b n m=0 k=0
  mkdir -p "$1"
  for d in "$1/$2"[0-9]*/; do
    [ -d "$d" ] || continue
    b=${d%/}; b=${b##*/}; n=${b#"$2"}
    [[ $n =~ ^[0-9]+$ ]] && [ "$((10#$n))" -gt "$m" ] && m=$((10#$n))
  done
  n=$((m + 1))
  until mkdir "$1/$2$n" 2> /dev/null; do n=$((n + 1)); k=$((k + 1)); [ $k -lt 100 ] || die "cannot make a folder in $1"; done
  NUM=$n
}

cmd_list() {
  local all= n c=0 s t frames
  [ "${1:-}" = --all ] && all=1
  [ -d "$F" ] || { say "no reports: no folder $F"; return 0; }
  for n in $(for d in "$F"/R[0-9]*/; do b=${d%/}; b=${b##*/}; [ -f "$d/report.txt" ] && echo "${b#R}"; done | sort -n); do
    N=$((10#$n)); D=$F/R$N
    sound || { say "R$N  unreadable (no proper session or frame)"; c=$((c + 1)); continue; }   # one bad report hides no other
    fields; state
    if [ -z "$all" ] && [ "$STATE" = declined -o "$STATE" = seen ]; then continue; fi
    printf 'R%s  %s  %s frame %s  "%s"\n' "$N" "$STATE" "$SESSION" "$FRAME" "$(field text)" | out
    c=$((c + 1))
  done
  for t in "$F"/sessions/S[0-9]*/tape; do   # crashed: no end line, and not written in the last minute
    [ -f "$t" ] || continue
    s=${t%/tape}; s=${s##*/}
    [[ $s =~ ^S[0-9]+$ ]] || continue
    [ "$(tail -n 1 "$t" | tr -d '\r' | cut -c1-4)" = "end " ] && continue
    [ -n "$(find "$t" -mmin -1)" ] && continue
    frames=$(grep -c '^f' "$t")
    printf '%s  crashed?  frames=%s  (play it: bash tools/report.sh crash %s)\n' "$s" "$frames" "$s" | out
    c=$((c + 1))
  done
  [ $c = 0 ] && say "no reports in $F"
  return 0
}

cmd_show() {
  local l
  load "$1"; fields; state
  while IFS= read -r l; do
    l=${l%$'\r'}
    case $l in "text "*) printf 'they said: "%s"\n' "${l#text }" ;; *) printf '%s\n' "$l" ;; esac
  done < "$D/report.txt" | out
  say "state: $STATE"
  if [ -f "$D/log.txt" ]; then say "log:"; out < "$D/log.txt"; else say "log: none"; fi
  if [ ! -s "$D/picture.png" ] && [ -f "$D/picture.ppm" ]; then
    node "$(own "$ROOT/bridge/ppm2png.mjs")" "$(own "$D/picture.ppm")" "$(own "$D/part.png")" > /dev/null 2>&1 && mv "$D/part.png" "$D/picture.png" || say "picture: could not make the png (node?)"
  fi
  if [ -s "$D/picture.png" ]; then rm -f "$D/picture.ppm"; say "picture: $(own "$D/picture.png")"; else say "picture: none"; fi
  if [ -f "$F/sessions/$SESSION/tape" ]; then say "tape: $(own "$F/sessions/$SESSION/tape")"; else say "tape: none for $SESSION"; fi
}

cmd_play() {
  local frame pic= full= args
  load "$1"; shift; fields; frame=$FRAME
  while [ $# -gt 0 ]; do
    case $1 in
      --frame|--picture) [ $# -ge 2 ] || die "$1 needs a value"
        if [ "$1" = --frame ]; then frame=$2; else pic=$2; fi; shift ;;
      --full) full=1 ;;
      *) die "$1? (--help)" ;;
    esac
    shift
  done
  [[ $frame =~ ^[0-9]+$ ]] || die "--frame $frame: a number of frames"
  case $pic in ''|/*|[A-Za-z]:*) ;; *) pic=$PWD/$pic ;; esac
  tape_of "$SESSION"
  args=(play "$TAPEF" --frame "$frame")
  [ -n "$pic" ] && args+=(--picture "$pic")
  [ -n "$full" ] && args+=(--full)
  run "${args[@]}"; exit $RC
}
sound() { [[ $(field session) =~ ^S[0-9]+$ ]] && [[ $(field frame) =~ ^[0-9]+$ ]]; }

cmd_check() {
  local line d
  load "$1"; fields; tape_of "$SESSION"
  run play "$TAPEF" --frame "$FRAME"
  case $RC in
    0) line="reproduced machine same frames=$FRAME" ;;
    1) d=$(grep -m 1 -o 'diverged.*' <<< "$RUN_OUT"); line="not-reproduced machine ${d:-diverged}" ;;
    4) line="not-reproduced machine the replay died before frame $FRAME" ;;
    *) exit $RC ;;
  esac
  state
  case $STATE in
    approved|declined|fixed|seen) addlog "note ${line#* }"; say "R$N: note ${line#* }" ;;   # the state stays
    *) addlog "$line"; say "R$N: $line" ;;
  esac
  exit $RC
}

cmd_crash() {
  tape_of "${1:-}"; run play "$TAPEF"; exit $RC
}

cmd_note() {
  local t
  load "$1"; shift; t=$(clean "$*"); [ -n "$t" ] || die "note: no text"
  addlog "note $(who) $t"; say "R$N: note"
}

cmd_fixed() {
  local sha note
  load "$1"; shift
  [ "${1:-}" = --commit ] && [ $# -ge 2 ] || die "fixed needs --commit SHA"
  sha=$2; shift 2
  [[ $sha =~ ^[0-9a-fA-F]{7,40}$ ]] || die "the commit is 7 to 40 hex digits"
  state
  [ "$STATE" = approved ] || refuse "R$N is $STATE: the owner must approve it first (approve R$N)"
  note=$(clean "$*")
  addlog "fixed $(who) commit=$sha${note:+ $note}"; say "R$N: fixed"
}

cmd_mark() {  # approve, decline, seen: the owner's
  local w=$1 st note
  case $w in approve) st=approved ;; decline) st=declined ;; seen) st=seen ;; esac
  [ "${FANG_OWNER:-}" = 1 ] || refuse "$w is the owner's decision (FANG_OWNER=1 is the owner's to set, not an agent's)"
  shift; load "$1"; shift
  note=$(clean "$*")
  addlog "$st owner${note:+ $note}"; say "R$N: $st"
}

cmd_new() {
  local src=$1 frame=$2 text build tape n
  [ $# -ge 3 ] || die "usage: new SESSION_OR_TAPE FRAME TEXT..."
  shift 2; text=$(clean "$*"); [ -n "$text" ] || die "new: the text is empty"
  if [[ $src =~ ^S[0-9]+$ ]]; then tape_of "$src"; tape=$TAPEF
  elif [ -f "$src" ]; then
    [ "$(head -n 1 "$src" | tr -d '\r')" = "tape 1" ] || die "not a tape of version 1: $src"; tape=$src
  else die "not a session (S12) or a tape file: $src"; fi
  n=$(grep -c '^f' "$tape")
  [[ $frame =~ ^[0-9]+$ ]] && [ "$frame" -ge 1 ] && [ "$frame" -le "$n" ] || die "frame $frame: 1 to $n on this tape"
  if [[ $src =~ ^S[0-9]+$ ]]; then SESSION=$src
  else take "$F/sessions" S; SESSION=S$NUM; cp "$tape" "$F/sessions/$SESSION/tape" || die "cannot copy the tape"; tape=$F/sessions/$SESSION/tape; fi
  build=$(clean "$(sed -n 's/^build //p;/^go$/q' "$tape" | head -n 1 | tr -d '\r')")
  take "$F" R
  printf '%s\n' "report 1" "text $text" "session $SESSION" "frame $frame" "build ${build:-unknown}" > "$F/R$NUM/report.txt"
  say "R$NUM"
}

cmd=${1:-}; [ $# -gt 0 ] && shift
case $cmd in
  list) cmd_list "$@" ;;
  show) cmd_show "$@" ;;
  play) cmd_play "$@" ;;
  check) cmd_check "$@" ;;
  crash) cmd_crash "$@" ;;
  note) cmd_note "$@" ;;
  fixed) cmd_fixed "$@" ;;
  approve|decline|seen) cmd_mark "$cmd" "$@" ;;
  new) cmd_new "$@" ;;
  folder) say "$F" ;;
  *) sed -n '2,/^# Exit/p' "$0" >&2; exit 2 ;;
esac
