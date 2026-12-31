#!/bin/bash
# A picture of how the player holds or swings something: eight moments, each from behind, a front quarter, the right and above (world/posecheck, software renderer, 3 s).
# Usage (Git Bash, after tools/check-poses.sh or wsl.sh EXAMPLES=posecheck tools/build-rustc.sh): bash tools/pose-sheet.sh WEAPON [WHAT] [KEYS]
#   WEAPON bat hatchet knife fists pistol shotgun rifle ak carbine revolver sawn_off crossbow machete fire_axe crowbar sledgehammer (posecheck's names)    WHAT blow blow2 met stop look hold in aim lean load lie lieup crawl flat room loadin    writes build/poses/WEAPON-WHAT.png
#   FANG_PARTS=WORD,WORD (in the environment): what is fitted to the gun (suppressor, red_dot, scope, foregrip, bipod, big_magazine ...)
#   FANG_BODY=1 or 2 (likewise): on the man or the woman of planar.rs (NAME-bodyN.png)
#   bash tools/pose-sheet.sh looks   the states of dress (posecheck's "sheet looks") into build/looks-sheet.png
#   bash tools/pose-sheet.sh slung   the long guns on the back with every pack, into build/slung-sheet.png
#   KEYS   a file of keys to look at in place of strikes.rs's: 18 numbers a line, as explained there
[ "$1" = "--help" ] || [ $# -lt 1 ] && { sed -n '2,9p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
what=${2:-blow}; mkdir -p build/poses; out=build/poses/$1-$what.png; keys=""
[ "$1" = looks ] && out=build/looks-sheet.png
[ "$1" = slung ] && out=build/slung-sheet.png
[ -n "$FANG_PARTS" ] && keys="FANG_PARTS=$FANG_PARTS" && out=build/poses/$1-$what-parts.png
[ -n "$FANG_BODY" ] && keys="$keys FANG_BODY=$FANG_BODY" && out=${out%.png}-body$FANG_BODY.png
if [ -n "$3" ]; then cp "$3" "build/poses/$1-$what.keys"; keys="$keys FANG_KEYS=$W/build/poses/$1-$what.keys"; fi
MSYS_NO_PATHCONV=1 node bridge/snapshot.mjs --frames 1 --out "$out" -- wsl -d rattle -u root -- env $keys "$W/build/posecheck-rustc" sheet "$1" "$what" 2>&1 | grep -v '^$' | tail -3
