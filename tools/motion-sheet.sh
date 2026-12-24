#!/bin/bash
# A contact sheet of how something moves: plays a scripted run of survival with everything of the richer look on, offscreen, and puts every Nth frame into one picture.
# The same script gives the same frames, so a sheet from before a change and one from after it are the same moments.
# Usage (Git Bash, after tools/build-vk-rustc.sh): bash tools/motion-sheet.sh NAME SCRIPT [EVERY]     writes build/motion/NAME.png; 10 to 30 s
#   SCRIPT is [[frames,keys,dx,dy,buttons,wheel],...] (bridge/README.md; a frame is 16 ms) or the name of a scene: idle walk run sneak fists bat shoot chase bitten shot pick door
#   FANG_SEA=1 with the sea (swimming, boats)
#   CMD="tp town; time 12:00"   console commands before the first frame     FROM=60  first frame shown     CROP=x,y,w,h  of the 1280 x 720 frame
#   COLS=6  pictures in a row   BIN=path/to/another/worldvk-rustc  another build, for a sheet from before     (all before the command)
[ "$1" = "--help" ] && { sed -n '2,9p' "$0"; exit 0; }
[ $# -ge 2 ] || { sed -n '4,9p' "$0" >&2; exit 2; }
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;; esac
name=$1; script=$2; every=${3:-6}
SHIFT=16; SNEAK=256; UP=4; DOWN=8; LEFT=1; RIGHT=2; E=1024
give=""; from=60
case "$script" in
  idle)   script="[[260,0]]"; every=${3:-20} ;;
  walk)   script="[[60,0],[120,$UP],[60,$DOWN]]" ;;
  run)    script="[[60,0],[60,$UP],[60,$((UP + SHIFT))],[60,0]]" ;;
  sneak)  script="[[40,0],[4,$SNEAK],[60,0],[120,$UP]]"; from=40 ;;
  fists)  script="[[60,0],[4,0,0,0,1],[40,0],[4,0,0,0,1],[40,0]]" ;;
  bat)    script="[[60,0],[4,0,0,0,1],[40,0],[4,0,0,0,1],[40,0]]"; give="give bat; " ;;
  shoot)  script="[[60,0],[40,0,0,0,2],[4,0,0,0,3],[40,0,0,0,2],[4,262144],[120,0]]"; give="give pistol; give ammo9 30; " ;;
  chase)  script="[[260,0]]"; give="zombies 6; "; from=20; every=${3:-10} ;;
  bitten) script="[[420,0]]"; give="zombies 3; "; from=240; every=${3:-7} ;;
  shot)   script="[[90,0,0,0,2],[4,0,0,0,3],[30,0,0,0,2],[4,0,0,0,3],[30,0,0,0,2],[4,0,0,0,3],[60,0,0,0,2]]"; give="give pistol; give ammo9 30; zombies 3; "; from=84 ;;
  # a tin dropped out of the inventory, a step back, then the camera swung to the side and E
  pick)   INV=$((1 << 33)); DROP=128; LOOK=$((1 << 42)); give="give beans 1; "; from=80; every=${3:-2}
          script="[[60,0],[1,$INV],[2,0],[1,$DROP],[2,0],[1,$INV],[2,0],[14,$DOWN],[1,$LOOK,850,0],[20,$LOOK],[1,$((LOOK + E))],[40,$LOOK]]" ;;
  door)   script="[[60,0],[4,$E],[60,0]]" ;;
esac
from=${FROM:-$from}
bin=${BIN:+$(cd "$(dirname "$BIN")" && pwd -W 2>/dev/null || pwd)/$(basename "$BIN")}
case "$bin" in "") bin="$W/build/worldvk-rustc" ;; [A-Za-z]:*) d=$(echo "${bin:0:1}" | tr 'A-Z' 'a-z'); bin="/mnt/$d${bin:2}" ;; esac
D=build/motion/$name.frames
rm -rf "$D"; mkdir -p "$D"
echo "$script" > "$D/script.json"
export MSYS_NO_PATHCONV=1
node bridge/snapshot.mjs --script "$D/script.json" --every "$every" --crop "${CROP:-320,90,640,600}" --out "$D/f.png" -- wsl -d rattle -u root -- env \
  VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib \
  FANG_PLAIN=1 FANG_SURVIVAL=1 FANG_VK_LOOK=1 FANG_HOUSES=1 "FANG_SEA=${FANG_SEA:-0}" FANG_VK_SIZE=1280x720 "FANG_CMD=$give${CMD:-tp town; time 12:00}" "$bin" > "$D/log.txt" 2>&1 || { tail -5 "$D/log.txt"; exit 1; }
python - "$D" "build/motion/$name.png" "$from" "${COLS:-6}" <<'P'
import os, re, sys
from PIL import Image, ImageDraw
d, out, first, cols = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
fs = sorted((int(re.findall(r'\d+', f)[-1]), f) for f in os.listdir(d) if re.search(r'\d+\.png$', f))
fs = [x for x in fs if x[0] >= first][:36]
if not fs: sys.exit('no frames: see log.txt')
w = 320
ims = []
for n, f in fs:
    im = Image.open(os.path.join(d, f)).convert('RGB')
    im = im.resize((w, im.height * w // im.width), Image.LANCZOS)
    ImageDraw.Draw(im).text((4, 2), str(n), fill=(255, 255, 0))
    ims.append(im)
h = ims[0].height
sheet = Image.new('RGB', (cols * w, (len(ims) + cols - 1) // cols * h))
for i, im in enumerate(ims): sheet.paste(im, (i % cols * w, i // cols * h))
sheet.save(out)
print(out, len(ims), 'frames')
P
