#!/bin/bash
# Reads, replays and tracks the reports filed from inside the game (docs/design/feedback.md, steps 2 and 3). The folder is $FANG_REPORTS, else
# FangReports in the user's home. The owner's decisions (approve, decline, seen) need FANG_OWNER=1, which an agent never sets by itself.
# Usage (Git Bash or Linux; ID is R3, r3 or 3):
#   bash tools/report.sh list [--all]                       one line a report, newest last; then the crashed sessions
#   bash tools/report.sh show ID                            the report, its state and log, the look, the picture and the tape
#   bash tools/report.sh play ID [--frame N] [--picture OUT.png] [--full]   plays the tape to the report's frame
#   bash tools/report.sh check ID                           plays to the frame; logs reproduced or not-reproduced (machine)
#   bash tools/report.sh crash S12                          plays a session's tape to its end; 3: it died in the same frame again
#   bash tools/report.sh note ID TEXT...                    a line of text, no state
#   bash tools/report.sh fixed ID --commit SHA [NOTE...]    only from the state approved
#   bash tools/report.sh approve|decline|seen ID [NOTE]     the owner's decisions (FANG_OWNER=1)
#   bash tools/report.sh new SESSION_OR_TAPE FRAME TEXT...  files a report on a session (S12, worldvk or rattlib) or on a tape file
#   bash tools/report.sh trouble [--about WHAT] [--file PATH]... TEXT...   files trouble with the engine: no session, up to 4 files of 64 KB
#   bash tools/report.sh search WHAT [QUESTION] [--from COMMIT] [--to COMMIT] [--fixed]   the first commit in which it is there (--fixed: gone)
#   bash tools/report.sh shorten WHAT [QUESTION] [--on COMMIT|here] [--minutes N]   leaves out of the session what does not matter for it
#       WHAT: a report, a session (S12) or a file. QUESTION, when no check failed and nothing died: --says REGEX (a line of the replay's text) or
#       --ask COMMAND (status 1: it is there, 0: it is not; it gets PROGRAM, SESSION, FRAME), for search also --changed; [--frame N]
#   bash tools/report.sh clip WHAT [--before COMMIT] [--after COMMIT] [--frame N] [--seconds N]   its last seconds on two builds: sheet.png, clip.png
#   bash tools/report.sh perf [P3|S12|R7|FILE] [--all]     why it was slow: a session's slow seconds beside its usual ones, and when they were
#       (--all: every second); without a name the newest log. perf list: which there are (every session with reports on has one; the last 20 stay)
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
is_rattlib() {  # the file $1 is a rattlib session: its first line starts "# session 1 "
  case $(head -n 1 "$1" | tr -d '\r') in "# session 1 "*) return 0 ;; *) return 1 ;; esac
}
rattlib_program() {  # the program=NAME of rattlib session $1, if it names one that can be run
  local h p; h=$(head -n 1 "$1" | tr -d '\r')
  [[ $h =~ (^|[[:space:]])program=([^[:space:]]*) ]] || return 0
  p=${BASH_REMATCH[2]}   # kept before the next match overwrites BASH_REMATCH
  [[ $p =~ ^[A-Za-z0-9_-]+$ ]] && echo "$p"
  return 0
}
fields() {  # SESSION and FRAME of the report, checked before anything uses them; a trouble report has neither
  SESSION=$(field session); FRAME=$(field frame)
  [ "$(field kind)" = trouble ] && return 0
  [[ $SESSION =~ ^S[0-9]+$ ]] || die "R$N: bad session value"
  [[ $FRAME =~ ^[0-9]+$ ]] || die "R$N: bad frame value"
}
playable() { [ "$(field kind)" = trouble ] && die "R$N is a trouble report: there is no session, so nothing to play"; return 0; }
state() {  # STATE: the state on the last line of log.txt that has one
  local l w; STATE=new
  [ -f "$D/log.txt" ] || return 0
  while IFS= read -r l; do
    w=${l%% *}
    case $w in reproduced|not-reproduced|approved|declined|fixed|seen) STATE=$w ;; esac
  done < "$D/log.txt"
}
again() {  # " again xN" when the log has N lines of the machine meeting the same failure again, else nothing
  local n=0
  [ -f "$D/log.txt" ] && n=$(grep -c '^note machine again ' "$D/log.txt")
  [ "${n:-0}" -gt 0 ] && printf ' again x%s' "$n"
  return 0
}
fail_lines() {  # the fail lines of the report at the frame of its first one, one a line, as the run printed them
  local l f1=
  while IFS= read -r l; do
    l=${l%$'\r'}
    [[ $l =~ ^fail\ frame=([0-9]+)\  ]] || continue
    [ -n "$f1" ] || f1=${BASH_REMATCH[1]}
    [ "${BASH_REMATCH[1]}" = "$f1" ] && printf '%s\n' "$l"
  done < "$D/report.txt"
  return 0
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
  local all= n c=0 s t frames p pl ab
  [ "${1:-}" = --all ] && all=1
  [ -d "$F" ] || { say "no reports: no folder $F"; return 0; }
  for n in $(for d in "$F"/R[0-9]*/; do b=${d%/}; b=${b##*/}; [ -f "$d/report.txt" ] && echo "${b#R}"; done | sort -n); do
    N=$((10#$n)); D=$F/R$N
    sound || { say "R$N  unreadable (no proper session or frame)"; c=$((c + 1)); continue; }   # one bad report hides no other
    fields; state
    if [ -z "$all" ] && [ "$STATE" = declined -o "$STATE" = seen ]; then continue; fi
    if [ "$(field kind)" = trouble ]; then
      ab=$(field about); [ -n "$ab" ] && ab="  (about $ab)"
      printf 'R%s  %s%s  trouble  "%s"%s\n' "$N" "$STATE" "$(again)" "$(field text)" "$ab" | out
    else
      printf 'R%s  %s%s  %s frame %s  "%s"\n' "$N" "$STATE" "$(again)" "$SESSION" "$FRAME" "$(field text)" | out
    fi
    c=$((c + 1))
  done
  for t in "$F"/sessions/S[0-9]*/tape; do   # crashed: no end line, and not written in the last minute
    [ -f "$t" ] || continue
    s=${t%/tape}; s=${s##*/}
    [[ $s =~ ^S[0-9]+$ ]] || continue
    if is_rattlib "$t"; then
      [ "$(tail -n 1 "$t" | tr -d '\r')" = "# end" ] && continue
      [ -n "$(find "$t" -mmin -1)" ] && continue
      p=$(rattlib_program "$t"); pl=; [ -n "$p" ] && pl="$p  "
      frames=frames=$(grep -cE '^tick([[:space:]]|$)' "$t")
      case $(tail -n 1 "$t") in "# died frame="*) frames=$(tail -n 1 "$t" | tr -d '\r' | cut -c3-) ;; *) [ "$frames" = frames=0 ] && frames="a script" ;; esac
      printf '%s  crashed?  %s%s  (play it: bash tools/report.sh crash %s)\n' "$s" "$pl" "$frames" "$s" | out
      c=$((c + 1)); continue
    fi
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
  local l x n
  load "$1"; fields; state
  while IFS= read -r l; do
    l=${l%$'\r'}
    case $l in "text "*) printf 'they said: "%s"\n' "${l#text }" ;; *) printf '%s\n' "$l" ;; esac
  done < "$D/report.txt" | out
  say "state: $STATE"
  if [ -f "$D/log.txt" ]; then say "log:"; out < "$D/log.txt"; else say "log: none"; fi
  if [ -f "$D/look.txt" ]; then say "look:"; sed 's/^/  /' "$D/look.txt" | out; fi
  if [ "$(field kind)" = trouble ]; then   # no tape and no picture: the files it came with
    n=0; for x in "$D"/files/*; do [ -f "$x" ] || continue; n=$((n + 1)); say "file: $(own "$x")"; done
    [ $n = 0 ] && say "files: none"
    return 0
  fi
  if [ ! -s "$D/picture.png" ] && [ -f "$D/picture.ppm" ]; then
    node "$(own "$ROOT/bridge/ppm2png.mjs")" "$(own "$D/picture.ppm")" "$(own "$D/part.png")" > /dev/null 2>&1 && mv "$D/part.png" "$D/picture.png" || say "picture: could not make the png (node?)"
  fi
  if [ -s "$D/picture.png" ]; then rm -f "$D/picture.ppm"; say "picture: $(own "$D/picture.png")"; else say "picture: none"; fi
  for x in short.txt short.tape sheet.png clip.png; do [ -f "$D/$x" ] && say "${x%.*}: $(own "$D/$x")"; done
  if [ -f "$F/sessions/$SESSION/tape" ]; then say "tape: $(own "$F/sessions/$SESSION/tape")"; else say "tape: none for $SESSION"; fi
}

cmd_play() {
  local frame pic= full= args
  load "$1"; shift; fields; playable; frame=$FRAME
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
sound() { [ "$(field kind)" = trouble ] && return 0; [[ $(field session) =~ ^S[0-9]+$ ]] && [[ $(field frame) =~ ^[0-9]+$ ]]; }

cmd_check() {
  local line d fl x printed miss=
  load "$1"; fields; playable; tape_of "$SESSION"
  run play "$TAPEF" --frame "$FRAME"
  # a rattlib report: its fail lines must come again, as the run printed them
  fl=$(fail_lines | out); printed=$(printf '%s\n' "$RUN_OUT" | tr -d '\r')
  if [ -n "$fl" ]; then
    while IFS= read -r x; do grep -qxF -- "$x" <<< "$printed" || miss=1; done <<< "$fl"
  fi
  case $RC in
    0) if [ -n "$miss" ]; then line="not-reproduced machine the check holds now"; else line="reproduced machine same frames=$FRAME"; fi ;;
    1) d=$(grep -m 1 -o 'diverged.*' <<< "$RUN_OUT")
       [ -n "$d" ] || d=$(sed -n 's/^fail frame=\([0-9]*\) line=[0-9]* same:.*/diverged by frame \1/p' <<< "$RUN_OUT" | head -n 1)
       line="not-reproduced machine ${d:-diverged}"
       if [ -n "$fl" ]; then if [ -n "$miss" ]; then line="$line; the check holds"; else line="$line; the check fails again"; fi; fi ;;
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
  local src=$1 frame=$2 text build tape n max prog h extra
  [ $# -ge 3 ] || die "usage: new SESSION_OR_TAPE FRAME TEXT..."
  shift 2; text=$(clean "$*"); [ -n "$text" ] || die "new: the text is empty"
  if [[ $src =~ ^S[0-9]+$ ]]; then tape_of "$src"; tape=$TAPEF
  elif [ -f "$src" ]; then
    if ! is_rattlib "$src" && [ "$(head -n 1 "$src" | tr -d '\r')" != "tape 1" ]; then die "not a tape of version 1 or a rattlib session: $src"; fi
    tape=$src
  else die "not a session (S12) or a tape file: $src"; fi
  if is_rattlib "$tape"; then
    # a script: its frames are its tick lines; without any, any frame from 1 on
    n=$(grep -cE '^tick([[:space:]]|$)' "$tape"); max=$n; [ "$n" = 0 ] && max=
    prog=$(rattlib_program "$tape"); [ -n "$prog" ] || die "new: the session names no program (program=NAME)"
    [[ $frame =~ ^[0-9]+$ ]] && [ "$frame" -ge 1 ] && { [ -z "$max" ] || [ "$frame" -le "$max" ]; } || die "frame $frame: 1 to ${max:-any} on this tape"
  else
    n=$(grep -c '^f' "$tape")
    [[ $frame =~ ^[0-9]+$ ]] && [ "$frame" -ge 1 ] && [ "$frame" -le "$n" ] || die "frame $frame: 1 to $n on this tape"
  fi
  if [[ $src =~ ^S[0-9]+$ ]]; then SESSION=$src
  else take "$F/sessions" S; SESSION=S$NUM; cp "$tape" "$F/sessions/$SESSION/tape" || die "cannot copy the tape"; tape=$F/sessions/$SESSION/tape; fi
  if is_rattlib "$tape"; then
    h=$(head -n 1 "$tape" | tr -d '\r'); build=
    [[ $h =~ (commit=[^[:space:]]+[[:space:]]+changed=[^[:space:]]+) ]] && build=$(clean "${BASH_REMATCH[1]}")
  else
    build=$(clean "$(sed -n 's/^build //p;/^go$/q' "$tape" | head -n 1 | tr -d '\r')")
  fi
  extra=(); [ -n "$prog" ] && extra=("program $prog")
  take "$F" R
  printf '%s\n' "report 1" "text $text" "session $SESSION" "frame $frame" ${extra[@]+"${extra[@]}"} "build ${build:-unknown}" > "$F/R$NUM/report.txt"
  say "R$NUM"
}

feedback() {  # runs tools/feedback/$1.py on Linux with the arguments after it; RC and RUN_OUT. The arguments go through a file: wsl.exe gives
  # its command line to a shell, and what a report says must not reach one
  local p=$1 a=$WORK/arguments log=$ROOT/$WORK/log; shift
  printf '%s\0' "$@" > "$ROOT/$a"
  if [ "$(uname)" = Linux ]; then bash "$ROOT/tools/feedback/run.sh" "$p" "$a" 2>&1 | out | tee "$log"; RC=${PIPESTATUS[0]}
  else bash "$ROOT/tools/wsl.sh" tools/feedback/run.sh "$p" "$a" 2>&1 | out | tee "$log"; RC=${PIPESTATUS[0]}; fi
  RUN_OUT=$(cat "$log")
}

subject() {  # what search, shorten and clip are about: N and D for a report (else empty), WORK with a copy of the session, KEY and FRAME
  local src=$1; N=; D=; KEY=; FRAME=
  if [[ $src =~ ^[Rr]?[0-9]+$ ]]; then
    load "$src"; fields; playable; tape_of "$SESSION"; KEY=$(field failed); NAME=R$N
  elif [[ $src =~ ^S[0-9]+$ ]]; then tape_of "$src"; NAME=$src
  elif [ -f "$src" ]; then TAPEF=$src; NAME=$(basename -- "$src" | LC_ALL=C tr -c 'A-Za-z0-9._\n-' _)
  else die "not a report, a session (S12) or a file: $src"; fi
  mkdir -p "$ROOT/build/feedback" && WORK=$(cd "$ROOT" && mktemp -d "build/feedback/work.XXXXXX") || die "cannot write $ROOT/build/feedback"
  trap 'rm -rf "${ROOT:?}/${WORK:?}"' EXIT   # in this checkout, where Linux finds it too
  cp "$TAPEF" "$ROOT/$WORK/session" || die "cannot write $ROOT/$WORK"
}

ask_with() {  # ARGS: the words after the subject, with the report's own question and frame when none is given
  ARGS=("$@")
  case " $* " in *" --says "*|*" --ask "*|*" --changed "*|*" --key "*) ;; *) [ -n "$KEY" ] && ARGS+=(--key "$KEY") ;; esac
  case " $* " in *" --frame "*) ;; *) [ -n "$FRAME" ] && ARGS+=(--frame "$FRAME") ;; esac
}

cmd_search() {
  local c word=broken-by
  [ $# -ge 1 ] || die "usage: search WHAT [QUESTION] [--from COMMIT] [--to COMMIT] [--fixed]"
  subject "$1"; shift; ask_with "$@"
  feedback search "$WORK/session" "${ARGS[@]}"
  case " $* " in *" --fixed "*) word=gone-with ;; esac
  grep -q '^unsure: ' <<< "$RUN_OUT" && word=maybe-$word
  c=$(sed -n 's/^found \([0-9a-f]\{7,40\}\) .*/\1/p' <<< "$RUN_OUT" | tail -n 1)
  [ -n "$N" ] && [ $RC = 0 ] && [ -n "$c" ] && addlog "note machine $word commit=$c"
  exit $RC
}

cmd_shorten() {
  local e
  [ $# -ge 1 ] || die "usage: shorten WHAT [QUESTION] [--on COMMIT|here] [--minutes N]"
  subject "$1"; shift; ask_with "$@"
  e=txt; [ "$(head -n 1 "$ROOT/$WORK/session" | tr -d '\r')" = "tape 1" ] && e=tape
  feedback shorten "$WORK/session" "$WORK/short.$e" "${ARGS[@]}"
  [ $RC = 0 ] || exit $RC
  if [ -n "$N" ]; then cp "$ROOT/$WORK/short.$e" "$D/short.$e" && say "short: $(own "$D/short.$e")"
  else cp "$ROOT/$WORK/short.$e" "$ROOT/build/feedback/$NAME.short.$e" && say "short: $(own "$ROOT/build/feedback/$NAME.short.$e")"; fi
  exit 0
}

cmd_clip() {
  local fixed= to fps
  [ $# -ge 1 ] || die "usage: clip WHAT [--before COMMIT] [--after COMMIT] [--frame N] [--seconds N]"
  command -v node > /dev/null || die "clip needs node"
  subject "$1"; shift; ARGS=("$@")
  case " $* " in *" --frame "*) ;; *) [ -n "$FRAME" ] && ARGS+=(--frame "$FRAME") ;; esac
  # after: the commit that fixed it, as the log says
  [ -n "$N" ] && [ -f "$D/log.txt" ] && fixed=$(sed -n 's/^fixed .*commit=\([0-9a-f]\{7,40\}\).*/\1/p' "$D/log.txt" | tail -n 1)
  case " $* " in *" --after "*) ;; *) [ -n "$fixed" ] && ARGS+=(--after "$fixed") ;; esac
  feedback frames "$WORK/session" "$WORK/pictures" "${ARGS[@]}"
  [ $RC = 0 ] || exit $RC
  fps=15; [ "$(ls "$ROOT/$WORK/pictures/before" | wc -l)" -gt 6 ] || fps=3   # a few moments, not a motion
  to=$D; [ -n "$N" ] || { to=$ROOT/build/feedback/$NAME.clip; mkdir -p "$to"; }
  node "$(own "$ROOT/tools/feedback/clip.mjs")" "$(own "$ROOT/$WORK/pictures/before")" "$(own "$ROOT/$WORK/pictures/after")" "$(own "$to")" --fps "$fps" || exit 2
  say "sheet (before, after, what differs): $(own "$to/sheet.png")"
  say "clip (before left, after right): $(own "$to/clip.png")"
  exit 0
}

logs() { ls "$F/perf" 2> /dev/null | grep -E '^P[0-9]+[.]txt$' | sort -V; }   # the performance logs, newest last
cmd_perf() {  # reads a performance log (world/worldvk/src/perf.rs); its numbers are taken as numbers only
  local what= all=0 p= q s
  while [ $# -gt 0 ]; do
    case $1 in
      --all) all=1 ;;
      -*) die "perf: $1? (--help)" ;;
      *) [ -z "$what" ] || die "perf: one log at a time"; what=$1 ;;
    esac
    shift
  done
  if [ "$what" = list ]; then
    for q in $(logs); do
      printf '%s  %s  %s seconds  %s\n' "${q%.txt}" "$(sed -n 's/^session //p' "$F/perf/$q" | head -n 1)" "$(grep -c '^s ' "$F/perf/$q")" "$(date -r "$F/perf/$q" '+%Y-%m-%d %H:%M')" | out
    done
    return 0
  fi
  if [ -z "$what" ]; then q=$(logs | tail -n 1); [ -n "$q" ] && p=$F/perf/$q
  elif [[ $what =~ ^[Pp][0-9]+$ ]]; then p=$F/perf/P${what#?}.txt
  elif [[ $what =~ ^[RrSs][0-9]+$ ]]; then
    s=S${what#?}
    case $what in [Rr]*) load "$what"; fields; playable; s=$SESSION ;; esac
    # the number of a session that left nothing is given again, so of several logs the newest
    for q in $(logs); do [ "$(sed -n 's/^session //p' "$F/perf/$q" | head -n 1 | tr -d '\r')" = "$s" ] && p=$F/perf/$q; done
  else p=$what; fi
  [ -n "$p" ] && [ -f "$p" ] || die "no performance log${what:+ for $what} (perf list says which there are)"
  [ "$(head -n 1 "$p" | tr -d '\r')" = "perf 1" ] || die "not a performance log of version 1: $p"
  say "$p"
  grep -E '^(session|build|gpu|frame|processors) ' "$p" | out
  awk -v all=$all -f "$ROOT/tools/feedback/perf.awk" "$p" | out
}

cmd_trouble() {  # a report on the engine or its pages: no session; up to 4 files, checked before anything is made
  local about= text build p b q re size i names=() files=() list
  while [ $# -gt 0 ]; do
    case $1 in
      --about) [ $# -ge 2 ] || die "--about needs a value"; about=$(clean "$2"); shift 2 ;;
      --file) [ $# -ge 2 ] || die "--file needs a path"; files+=("$2"); shift 2 ;;
      --*) die "$1? (--help)" ;;
      *) break ;;
    esac
  done
  text=$(clean "$*"); [ -n "$text" ] || die "trouble: the text is empty"
  [ "${#files[@]}" -le 4 ] || die "trouble: at most 4 files, not ${#files[@]}"
  re='^[A-Za-z0-9][A-Za-z0-9._ -]*$'
  for p in ${files[@]+"${files[@]}"}; do
    [ -f "$p" ] && [ -r "$p" ] || die "trouble: not a readable file: $p"
    size=$(wc -c < "$p" | tr -d ' ')
    [ "$size" -le 65536 ] || die "trouble: $p is bigger than 64 KB"
    b=$(basename -- "$p")
    [[ $b =~ $re ]] || die "trouble: a file name with odd characters: $b"
    for q in ${names[@]+"${names[@]}"}; do [ "$q" = "$b" ] && die "trouble: two files named $b"; done
    names+=("$b")
  done
  build=$(clean "$(bash "$ROOT/tools/build-stamp.sh" 2> /dev/null)")
  take "$F" R
  if [ "${#files[@]}" -gt 0 ]; then
    mkdir -p "$F/R$NUM/files"
    for i in "${!files[@]}"; do cp -- "${files[$i]}" "$F/R$NUM/files/${names[$i]}" || die "cannot copy ${files[$i]}"; done
  fi
  { printf '%s\n' "report 1" "text $text" "kind trouble"
    [ -n "$about" ] && printf '%s\n' "about $about"
    printf '%s\n' "build ${build:-unknown}"; } > "$F/R$NUM/report.txt"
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
  trouble) cmd_trouble "$@" ;;
  search) cmd_search "$@" ;;
  shorten) cmd_shorten "$@" ;;
  clip) cmd_clip "$@" ;;
  perf) cmd_perf "$@" ;;
  folder) say "$F" ;;
  *) sed -n '2,/^# Exit/p' "$0" >&2; exit 2 ;;
esac
