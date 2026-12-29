#!/bin/bash
# Checks that the game takes every sound it has in sounds/, read by the game's own code (worldvk --check-sounds; no graphics, no sound device), and that
# one bad file silences only itself.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-sounds.sh     first: tools/build-vk-rustc.sh; about 2 s
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
B=$PWD/build/worldvk-rustc
[ -x "$B" ] || { echo "FAIL $B is not there: tools/build-vk-rustc.sh first"; exit 1; }
rc=0
"$B" --check-sounds || rc=1
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
cp -r sounds "$W/"
for i in $(seq 40); do echo "in    extra$i 0 0..1"; done >> "$W/sounds/step.patch"
said=$(cd "$W" && "$B" --check-sounds); code=$?
all=$(sed -n 's/^FAIL [0-9]* of \([0-9]*\) sounds.*/\1/p' <<< "$said")
if [ $code = 1 ] && [ -n "$all" ] && grep -q "^FAIL $((all - 1)) of $all sounds" <<< "$said" && grep -q '^FAIL sounds/step.patch: .* inputs' <<< "$said"; then
  echo "PASS a sound with too many inputs is told, and the $((all - 1)) others are heard"
else
  echo "FAIL a sound with too many inputs:"; echo "$said"; rc=1
fi
exit $rc
