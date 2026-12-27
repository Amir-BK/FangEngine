#!/bin/bash
# Checks that a film's frame depends on where the camera is and not on how it came there (offline.rs): one that flies in at 900 km/h and one that has stood there see the same.
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/check-offline.sh     40 s; PASS or FAIL, and build/offline/same.png (flown in | stood there | difference, 4 times)
#   What differs has to be larger than an edge of a shadow: a shadow map's texels lie a little differently after another way, less than a pixel.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build/offline
export MSYS_NO_PATHCONV=1
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) W="/mnt/$(echo "${W:0:1}" | tr 'A-Z' 'a-z')${W:2}" ;; esac
scene() { printf '%s\n' "island film-one km 3" "origin airfield" "time 12:00" "weather clear" "length 4" "path low -200 -30 up 30, 300 60 up 18" "shot 0 to 2 $1 look 700 120" "shot 2 to 4 at 300 60 up 18 look 700 120"; }
scene "on low" > build/offline/flown.scene
scene "at 300 60 up 18" > build/offline/stood.scene
one() {
  node tools/film-same.mjs build/offline/$1.rgba 111 wsl -d rattle -u root -- env VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib \
    FANG_SCENE_HOLD=10 "FANG_SCENE=$W/build/offline/$1.scene" FANG_VK_HUD=0 FANG_VK_SIZE=960x540 FANG_OFFLINE=1 "$W/build/worldvk-rustc" > build/offline/$1.txt
}
one flown & a=$!; one stood & b=$!
wait $a && wait $b || { echo "FAIL offline: a run ended early, see build/offline/"; exit 1; }
python - <<'P'
import sys
import numpy as np
from PIL import Image
a, b = [np.fromfile(f"build/offline/{s}.rgba", np.uint8).reshape(540, 960, 4)[:, :, :3].astype(int) for s in ("flown", "stood")]
d = np.abs(a - b).max(2)
Image.fromarray(np.hstack([a, b, np.repeat(np.minimum(d * 4, 255)[:, :, None], 3, 2)]).astype(np.uint8)).save("build/offline/same.png")
on = d > 24
core = on[:-2, :-2]
for y in range(3):
    for x in range(3):
        core = core & on[y:y + 538, x:x + 958]
n = int(core.sum())
print(("PASS" if n <= 3 else "FAIL") + f" offline: {n} places of 3 x 3 pixels differ (at most 3), {int(on.sum())} single pixels")
sys.exit(n > 3)
P
