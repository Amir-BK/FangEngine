#!/bin/bash
# Checks the rules of the inventory (world/gamerules) as the games have them: 400,000 random operations, and that world/gamerules_rs is up to date. Linux; a few seconds.
#   bash tools/wsl.sh tools/check-pack.sh
[ "${1:-}" = "--help" ] && { sed -n '2,3p' "$0"; exit 0; }
set -euo pipefail
cd "$(dirname "$0")/.."
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
bash tools/strip.sh --check
rustc --edition 2021 -O -C overflow-checks=on -D warnings --crate-type rlib --crate-name gamerules_rs -o "$T/libgamerules_rs.rlib" world/gamerules_rs/src/lib.rs
rustc --edition 2021 -O -C overflow-checks=on -D warnings --extern gamerules_rs="$T/libgamerules_rs.rlib" -o "$T/packcheck" world/packcheck/src/main.rs
"$T/packcheck"
