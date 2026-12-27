#!/bin/bash
# Scenes' cameras, played without a picture: of each shot, how low over the ground it comes and how much it trembles from frame to frame (docs/design/scenes.md).
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-camera.sh [--no-build] [FILE.scene ...]     about 1 min for all of world/scenes; a FAIL is a shot in the ground or one that jolts
[ "$1" = "--help" ] && { sed -n '2,3p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build
if [ "$1" = --no-build ]; then shift; else EXAMPLES=stagecheck bash tools/build-rustc.sh > build/camera-build.txt 2>&1 || { grep -m5 -A9 '^error' build/camera-build.txt; echo "FAIL build"; exit 1; }; fi
[ $# -gt 0 ] || set -- world/scenes/*.scene world/scenes/*/*.scene
printf '%s\n' "$@" | xargs -P 6 -I{} sh -c 'build/stagecheck-rustc --camera "{}" 2>&1 | grep -E "^(PASS|FAIL)|lifted|panicked"' | sort > build/camera.txt
cat build/camera.txt
! grep -q "^FAIL\|panicked" build/camera.txt
