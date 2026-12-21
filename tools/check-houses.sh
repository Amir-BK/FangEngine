#!/bin/bash
# Checks the Rust port of the house planner (examples/worldgen/src/house*.rs, see docs/design/houses.md part 1) against the
# original JavaScript (ZombieGame public/floorplan.js and the modules it uses, read by absolute path through tools/golden/houses.mjs;
# set ZOMBIEGAME_PUBLIC to move it). Two checks, both must pass:
#   1. golden: 600 plans (3 cases x seeds 0..199) printed by housecheck golden and by houses.mjs must be identical text.
#   2. properties: housecheck checks the converted plans of 3600 seeds (1200 per case) for reach, cover, openings, front door,
#      stairs, windows and determinism; prints ALL PASS when every property holds.
#   bash tools/check-houses.sh          build (rustc, -D warnings), then both checks
#   bash tools/check-houses.sh --help   this text
# Run from Git Bash on Windows (node here, the compiler in the WSL distro `rattle`, as tools/check-organic.sh) or on Linux.
set -euo pipefail
case ${1:-} in
  -h|--help) sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
  "") ;;
  *) echo "usage: $0 [--help]" >&2; exit 2 ;;
esac
P=$(cd "$(dirname "$0")/.." && pwd)
O=$P/build/houses
mkdir -p "$O"
node_path() { if command -v cygpath >/dev/null 2>&1; then cygpath -m "$1"; else echo "$1"; fi; }
bin_path() { if command -v wsl.exe >/dev/null 2>&1; then echo "/mnt/$(echo "$P" | sed 's#^/\([a-zA-Z]\)/#\L\1/#')/build/housecheck-rustc"; else echo "$P/build/housecheck-rustc"; fi; }
run_rust() {   # run the built housecheck with the given argument
  if command -v wsl.exe >/dev/null 2>&1; then
    MSYS_NO_PATHCONV=1 wsl.exe -d "${RATTLE_DISTRO:-rattle}" -u root -- "$(bin_path)" "$@"
  else
    "$(bin_path)" "$@"
  fi
}

echo "== port, rustc -D warnings"
(cd "$P" && bash tools/wsl.sh EXAMPLES=housecheck tools/build-rustc.sh)

echo "== golden: original (node) against port (rustc)"
run_rust golden > "$O/golden-rust.txt"
node "$(node_path "$P/tools/golden/houses.mjs")" --compare "$(node_path "$O/golden-rust.txt")"

echo "== properties (port, rustc)"
run_rust
echo "OK"
