#!/bin/bash
# Films all scenes of a folder, two at a time, and joins them to one film in the order of their names (docs/design/scenes.md, "The showcase").
# Usage (Git Bash, after tools/build-vk-rustc.sh; needs ffmpeg): bash tools/reel.sh world/scenes/showcase [WORD ...]     writes build/films/showcase.mp4, and each scene's own film and sheet
#   WORD ...     only the scenes whose names have one of these words, and no joined film
#   AT_ONCE=2    how many at the same time       SHEET=1, FINAL=1, SIZE, FPS, TILES: as tools/film.sh has them; begin with SHEET=1 (build/films/showcase-look.mp4)
[ "$1" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
[ -d "$1" ] || { sed -n '3,5p' "$0" >&2; exit 2; }
dir=$(cd "$1" && pwd); shift
cd "$(dirname "$0")/.."
D=build/films; mkdir -p $D
end=""; [ "$SHEET" = 1 ] && end=-look
films=()
for f in "$dir"/*.scene; do
  n=$(basename "$f" .scene)
  if [ $# -gt 0 ]; then yes=0; for w in "$@"; do case "$n" in *"$w"*) yes=1 ;; esac; done; [ $yes = 1 ] || continue; fi
  films+=("$n")
done
[ ${#films[@]} -gt 0 ] || { echo "reel: no scene of that name in $dir" >&2; exit 2; }
# (an old film of a scene that fails now must not pass for a new one)
for n in "${films[@]}"; do rm -f "$D/$n$end.mp4" "$D/$n$end.png"; done
one() { # DIR NAME WAIT: the first ones start 1.5 s apart, for AMD's driver may crash when several start at once
  sleep "$3"
  bash tools/film.sh "$1/$2.scene" "$2" > "build/films/$2.reel" 2>&1 || echo "FAIL $2: $(grep -E "line [0-9]|the scene|failed" "build/films/$2.reel" | head -3)"
}
export -f one
k=0
for n in "${films[@]}"; do
  w=0; [ $k -lt "${AT_ONCE:-2}" ] && w=$((k * 3 / 2)); k=$((k + 1))
  printf '%s\0%s\0%s\0' "$dir" "$n" "$w"
done | xargs -0 -n 3 -P "${AT_ONCE:-2}" bash -c 'one "$@"' _
bad=0
for n in "${films[@]}"; do [ -s "$D/$n$end.mp4" ] && echo "$D/$n$end.mp4" || bad=1; done
[ $bad = 0 ] || exit 1
[ $# -eq 0 ] || exit 0
name=$(basename "$dir")$end
for n in "${films[@]}"; do echo "file '$n$end.mp4'"; done > "$D/$name.txt"
ffmpeg -v error -y -f concat -safe 0 -i "$D/$name.txt" -c copy "$D/$name.mp4" && echo "wrote $D/$name.mp4"
