#!/bin/bash
# Checks the Rust port of the organic street layout (examples/worldgen/src/organic_streets.rs, organic_rng.rs) against the
# original JavaScript (ZombieGame public/organic-streets.js, read by absolute path; set ZOMBIEGAME_PUBLIC to move it).
# Every case of tools/organic/cases.txt is laid out by both, and the canonical text dumps (every street with its path points
# and cuts, the gates, courts, segments, approaches, frontages, and the next draw of the rng) must be identical.
#   bash tools/check-organic.sh              node + rustc (-D warnings)
#   bash tools/check-organic.sh --rattle     and also the Rattle compiler: its dump must have the same hash
#   bash tools/check-organic.sh --math       and also js_sin/js_cos/js_atan2/js_hypot against node on 3.2 million samples
# Run from Git Bash on Windows (node here, the compilers in the WSL distro `rattle`, as tools/build.sh) or on Linux.
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
O=$P/build/organic
mkdir -p "$O"
RATTLE=0
MATH=0
for a in "$@"; do
  case $a in
    --rattle) RATTLE=1 ;;
    --math) MATH=1 ;;
    *) echo "usage: $0 [--rattle] [--math]" >&2; exit 2 ;;
  esac
done
lin() {   # run tools/organic/linux-check.sh <mode> in Linux
  if command -v wsl.exe >/dev/null 2>&1; then
    local lp
    lp=$(echo "$P" | sed 's#^/\([a-zA-Z]\)/#/mnt/\L\1/#')
    MSYS_NO_PATHCONV=1 wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- bash "$lp/tools/organic/linux-check.sh" "$@"
  else
    bash "$P/tools/organic/linux-check.sh" "$@"
  fi
}
node_path() { if command -v cygpath >/dev/null 2>&1; then cygpath -m "$1"; else echo "$1"; fi; }

echo "== original (node)"
node "$(node_path "$P/tools/organic/dump.mjs")" "$(node_path "$P/tools/organic/cases.txt")" "$(node_path "$O/dump-js.txt")"
CASES=$(grep -vc '^#' "$P/tools/organic/cases.txt")
echo "$CASES cases, $(wc -l < "$O/dump-js.txt") lines"

echo "== port, rustc -D warnings"
lin rustc
cmp "$O/dump-js.txt" "$O/dump-rustc.txt" && echo "rustc dump identical to the original"
HASH=$(sha256sum "$O/dump-js.txt" | cut -d' ' -f1)

if [ $RATTLE = 1 ]; then
  echo "== port, Rattle compiler"
  lin rattle
  cmp "$O/dump-js.txt" "$O/dump-rattle.txt" && echo "rattle dump identical to the original"
  [ "$(sha256sum "$O/dump-rattle.txt" | cut -d' ' -f1)" = "$HASH" ] && echo "same hash $HASH"
fi

if [ $MATH = 1 ]; then
  echo "== maths (node's results as bit patterns)"
  node "$(node_path "$P/tools/organic/mathgen.mjs")" "$(node_path "$O/math.txt")"
  lin math
fi
echo "OK"
