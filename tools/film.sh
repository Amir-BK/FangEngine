#!/bin/bash
# Films a scene (docs/design/scenes.md): plays it offscreen, no window, with its sound, and writes a film and a contact sheet. The same file gives the same film.
# Usage (Git Bash, after tools/build-vk-rustc.sh; needs ffmpeg): bash tools/film.sh FILE.scene [NAME]     writes build/films/NAME.mp4 and NAME.png (NAME: the file's)
#   SHEET=1        only a quick look: 10 pictures a second, small, no sound; NAME-look.mp4 and NAME-look.png. Begin with this
#   FINAL=1        the film itself, slowly (1 to 2 s a picture of 1920x1080 with blur): nothing pops up, detail far off, 4 samples a pixel
#                  (offline.rs; SUPER=2 is its part, OFFLINE=1 only what does not pop)
#   BLUR=5         blur by movement, as behind a film camera's shutter: on by itself but for SHEET=1 (and FPS=40, which it does not go into); BLUR=1: none
#   FROM=4 TO=9    only these seconds (what is before them is played, not kept); SPANS=1-3,6-9: only those, black between     FPS=50  pictures a second: 50, 40, 25, 20, 10
#   SIZE=1920x1080 the picture; 1920x804 is the wide format (2.39 to 1)             TILES=20  pictures in the sheet
#   KEYS.json in the place of FILE.scene: somebody plays, with the screen's words and numbers. Rows as in tools/film.mjs, HOLD=60 pictures before the first; the mode by NAME=value
#   LOG=1          a line each second with where everybody is, in metres of the scene     NAME=value after NAME goes to the program
#   A mistake in the file: every bad line with its number, and exit status 1.
[ "$1" = "--help" ] && { sed -n '2,12p' "$0"; exit 0; }
[ $# -ge 1 ] || { sed -n '3,12p' "$0" >&2; exit 2; }
set -e
linux() { case "$1" in [A-Za-z]:*) echo "/mnt/$(echo "${1:0:1}" | tr 'A-Z' 'a-z')${1:2}" ;; *) echo "$1" ;; esac; }
[ -f "$1" ] || { echo "film: no file $1" >&2; exit 2; }
file=$(linux "$(cd "$(dirname "$1")" && (pwd -W 2>/dev/null || pwd))/$(basename "$1")")
case "$1" in *.json) keys="$(cd "$(dirname "$1")" && (pwd -W 2>/dev/null || pwd))/$(basename "$1")" ;; esac
name=$(basename "$1" .scene); name=${name%.json}; shift
case "${1:-=}" in *=*) ;; *) name=$1; shift ;; esac
cd "$(dirname "$0")/.."
W=$(linux "$(pwd -W 2>/dev/null || pwd)")
hold=${HOLD:-60}
sound=1
if [ "$SHEET" = 1 ]; then name=$name-look; [ -n "$keys" ] || { FPS=${FPS:-10}; hold=30; }; SIZE=${SIZE:-960x540}; sound=0; fi
fps=${FPS:-50}
if [ "$FINAL" = 1 ]; then SUPER=${SUPER:-2}; OFFLINE=1; fi
[ "$SHEET" = 1 ] || [ "$fps" = 40 ] || BLUR=${BLUR:-5}
export SUPER=${SUPER:-1} BLUR=${BLUR:-1}
SIZE=${SIZE:-1920x1080}
drawn=$((${SIZE%x*} * SUPER))x$((${SIZE#*x} * SUPER))
D=build/films
mkdir -p "$D"
rm -f "$D/$name.mp4" "$D/$name.png" "$D/$name.wav" "$D/$name.silent.mp4"
snd=(); [ $sound = 1 ] && snd=(FANG_VK_SOUND=1 "FANG_VK_SOUND_WAV=$W/$D/$name.wav")
what=("FANG_SCENE=$file" FANG_SCENE_HOLD=$hold FANG_SCENE_LOG=${LOG:-0} FANG_VK_HUD=0)
[ -n "$keys" ] && { what=(FANG_SURVIVAL=1); export KEYS="$keys"; }
export MSYS_NO_PATHCONV=1
node tools/film.mjs "$D/$name.silent.mp4" "$fps" $hold "${FROM:-0}" "${TO:-0}" wsl -d rattle -u root -- env \
  VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib \
  "${what[@]}" FANG_VK_FILL=1 "FANG_VK_SIZE=$drawn" FANG_OFFLINE=${OFFLINE:-0} "${snd[@]}" "$@" "$W/build/worldvk-rustc" 2>&1 \
  | tee "$D/$name.log" | grep -E "^(film|scene|worldvk):|panicked|error" | grep -v "scene: length" || true
[ -s "$D/$name.silent.mp4" ] && grep -q "^film: .* frames of" "$D/$name.log" || { echo "film: failed, see $D/$name.log" >&2; exit 1; }
if [ $sound = 1 ] && [ -s "$D/$name.wav" ]; then
  # (the sound begins with the frames before the first second)
  skip=$(python -c "print($hold/$fps + ${FROM:-0})")
  ffmpeg -y -loglevel error -i "$D/$name.silent.mp4" -ss "$skip" -i "$D/$name.wav" -map 0:v -map 1:a -c:v copy -c:a aac -b:a 192k -shortest -movflags +faststart "$D/$name.mp4"
  rm -f "$D/$name.silent.mp4" "$D/$name.wav"
else
  mv "$D/$name.silent.mp4" "$D/$name.mp4"
fi
python - "$D/$name.mp4" "$D/$name.png" "${FROM:-0}" "${TILES:-20}" "$fps" <<'P'
import os, subprocess, sys, tempfile
from PIL import Image, ImageDraw
film, out, first, tiles = sys.argv[1], sys.argv[2], float(sys.argv[3]), int(sys.argv[4])
long = float(subprocess.run(['ffprobe', '-v', 'error', '-select_streams', 'v', '-show_entries', 'stream=nb_frames', '-of', 'csv=p=0', film], capture_output=True, text=True).stdout)
fps, tiles = float(sys.argv[5]), min(tiles, int(long))
at = [int((i + 0.5) * long / tiles) for i in range(tiles)]
with tempfile.TemporaryDirectory() as d:
    subprocess.run(['ffmpeg', '-loglevel', 'error', '-i', film, '-vf', 'select=' + '+'.join(f'eq(n\\,{n})' for n in at) + ',scale=480:-2', '-fps_mode', 'passthrough', os.path.join(d, '%03d.png')], check=True)
    ims = [Image.open(os.path.join(d, f)).convert('RGB') for f in sorted(os.listdir(d))][:tiles]
cols = min(4, len(ims))
w, h = ims[0].size
sheet = Image.new('RGB', (cols * w, (len(ims) + cols - 1) // cols * h))
for i, im in enumerate(ims):
    says = f'{first + at[i] / fps:.1f} s'
    dr = ImageDraw.Draw(im)
    dr.text((5, 3), says, fill=(0, 0, 0))
    dr.text((4, 2), says, fill=(255, 255, 0))
    sheet.paste(im, (i % cols * w, i // cols * h))
sheet.save(out)
P
echo "wrote $D/$name.mp4 $D/$name.png"
