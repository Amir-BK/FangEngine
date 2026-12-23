#!/bin/bash
# Checks rattlib: rattlibcheck passes, each game's examples/NAME/play.txt passes with no warning, and two runs give the same bytes.
# No sound is played: each game's mix is written to build/rattlib/NAME.wav (rattlibcheck leaves sound-NAME.wav of the ready sounds).
#   bash tools/check-rattlib.sh                    build with rustc and check bricks, roller, rattlibcheck, pictures, skyhop, starlane, gallery, invaders, jumper and snake
#   EXAMPLES=mygame bash tools/check-rattlib.sh    only your own program examples/mygame (it needs a play.txt)
#   --no-build         check the programs already in build/
#   --allow-warnings   a warn line does not fail the check
#   --vk               also play roller, pictures and starlane on Vulkan, offscreen: the same text but for the pixels; counts the pixels
#                      that differ in pictures
#   --rattle           also build with the Rattle compiler (dev and -O3) and require the same text as rustc's
# Run from Git Bash on Windows (it goes on in the WSL distro) or on Linux. The texts are kept in build/rattlib/.
[ "$1" = "--help" ] && { sed -n '2,10p' "$0"; exit 0; }
set -euo pipefail
cd "$(dirname "$0")/.."
EXAMPLES=${EXAMPLES:-"bricks roller rattlibcheck pictures skyhop starlane gallery invaders jumper snake"}
EXAMPLES=${EXAMPLES//,/ }
if [ "$(uname -s)" != Linux ] && command -v wsl.exe >/dev/null 2>&1; then
  exec bash tools/wsl.sh "EXAMPLES=${EXAMPLES// /,}" tools/check-rattlib.sh "$@"   # no spaces cross into WSL
fi
BUILD=1; STRICT=1; VK=0; RATTLE_TOO=0
for a in "$@"; do
  case $a in
    --no-build) BUILD=0 ;;
    --allow-warnings) STRICT=0 ;;
    --vk) VK=1 ;;
    --rattle) RATTLE_TOO=1 ;;
    *) echo "usage: $0 [--no-build] [--allow-warnings] [--vk] [--rattle]" >&2; exit 2 ;;
  esac
done
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
O=build/rattlib
mkdir -p "$O"
mkdir -p build/shots   # some play.txt take a picture there
status=0
fail() { echo "FAIL $*" >&2; status=1; }

# The programs with the Rattle compiler, as tools/build.sh does it (which does not know these crates).
build_rattle() { # SUFFIX [compiler flags]
  local sfx=$1; shift
  local REPO=${RATTLE_REPO:-/root/rattle}
  local L=$REPO/rattle/library
  local RC=${RATTLE:-$REPO/rattle/build/rattle}
  [ -x "$RC" ] || RC=$REPO/rattle/build/stage2/rattle
  [ -x "$RC" ] || { echo "error: no Rattle compiler found; run tools/bootstrap-rattle.sh" >&2; exit 1; }
  local W ex lib deps extra
  W=$(mktemp -d)   # a copy on the Linux filesystem is much faster to compile from than a Windows mount
  cp -r fang rattlib examples "$W/"
  for ex in $EXAMPLES; do
    deps=core,std,fang,rattlib; extra=""
    lib=${ex%vk}lib
    if [ -f "examples/$lib/src/lib.rs" ]; then deps=$deps,$lib; extra="$lib=$W/examples/$lib/src/lib.rs,core,std,fang,rattlib"; fi
    "$RC" build --unproved --crate-name $ex --output "$W/$ex" \
      --library-crates core,os,access,heap,global,alloc,std "$@" \
      core=$L/core/src/lib.rt os=$L/os/src/lib.rt,core access=$L/access/src/lib.rt,core,os \
      heap=$L/heap/src/lib.rt,core,access,os global=$L/global/src/lib.rt,core \
      alloc=$L/alloc/src/lib.rt,core,global std=$L/std/src/lib.rt,core,access,alloc,global,heap,os \
      fang="$W/fang/src/lib.rs",core,std rattlib="$W/rattlib/src/lib.rs",core,std,fang $extra \
      $ex="$W/examples/$ex/src/main.rs",$deps || { rm -rf "$W"; echo "error: $ex does not build with the Rattle compiler ($sfx)" >&2; exit 1; }
    cp "$W/$ex" "build/$ex-rattle-$sfx"
  done
  rm -rf "$W"
}

# Runs one program into a file: run BINARY NAME OUTFILE
run() {
  local bin=$1 ex=$2 out=$3
  [ -x "$bin" ] || { echo "missing $bin" >&2; exit 1; }
  if [ "$ex" = rattlibcheck ]; then
    "$bin" > "$out" || return 1
  else
    # the run's sound goes to $O/NAME.wav: the same bytes from every build
    "$bin" --run "examples/$ex/play.txt" --wav "$O/$ex.wav" > "$out" || return 1
  fi
}

for ex in $EXAMPLES; do
  [ "$ex" = rattlibcheck ] || [ -f "examples/$ex/play.txt" ] || { echo "error: examples/$ex/play.txt is missing" >&2; exit 1; }
done
if [ $BUILD = 1 ]; then
  more=""; [ $VK = 1 ] && more="rollervk picturesvk starlanevk"
  EXAMPLES="$EXAMPLES $more" bash tools/build-rattlib.sh
fi

for ex in $EXAMPLES; do
  rm -f "$O/$ex.wav" "$O/$ex-rustc.wav"   # a run that stops early writes none, and an old one must not stand in
  run build/$ex-rustc $ex "$O/$ex-rustc.txt" || fail "$ex: exit status not 0"
  [ ! -f "$O/$ex.wav" ] || cp "$O/$ex.wav" "$O/$ex-rustc.wav"
  run build/$ex-rustc $ex "$O/$ex-again.txt" || true
  cmp -s "$O/$ex-rustc.txt" "$O/$ex-again.txt" || fail "$ex: two runs differ (compare $O/$ex-rustc.txt and $O/$ex-again.txt)"
  [ ! -f "$O/$ex-rustc.wav" ] || cmp -s "$O/$ex-rustc.wav" "$O/$ex.wav" || fail "$ex: two runs give different sound (compare $O/$ex-rustc.wav and $O/$ex.wav)"
  if [ "$ex" = rattlibcheck ]; then
    [ "$(tail -1 "$O/$ex-rustc.txt")" = "ALL PASS" ] || fail "$ex: not ALL PASS"
    echo "== $ex: $(grep -c '^PASS' "$O/$ex-rustc.txt") PASS"
    grep -v '^PASS' "$O/$ex-rustc.txt" || true
  else
    echo "== $ex ($O/$ex-rustc.txt)"
    grep -E '^(warn|fail|done|script)' "$O/$ex-rustc.txt" || true
    grep -q '^done ' "$O/$ex-rustc.txt" || fail "$ex: the run did not reach its end"
    if [ $STRICT = 1 ] && grep -q '^warn ' "$O/$ex-rustc.txt"; then fail "$ex: it has warnings (--allow-warnings to let them pass)"; fi
  fi
done

# A picture file that is not there ends the program: status 2 and a line that names it.
case " $EXAMPLES " in *" pictures "*)
  printf 'wait 1\nenter 1\n' > "$O/missing.txt"
  code=0; build/pictures-rustc --run "$O/missing.txt" > "$O/missing.out" 2>&1 || code=$?
  [ $code = 2 ] && grep -q 'load_image("build/no-such-picture.png"): cannot read the file' "$O/missing.out" || fail "pictures: a missing picture file: status $code, not 2 with its name (see $O/missing.out)"
esac

# Vulkan: rollerlib's game again. The text is the software run's but for the hash of the pictures.
no_pixels() { sed 's/ pixels=[0-9a-f]*$//' "$1"; }
run_vk() { # BINARY OUTFILE (what fangvk says about the device goes to stderr)
  [ -x "$1" ] || { echo "missing $1" >&2; exit 1; }
  "$1" --run examples/roller/play.txt --wav "$O/vk.wav" > "$2" 2> "$2.log"
}
if [ $VK = 1 ]; then
  rm -f "$O/vk.wav" "$O/vk-sw.wav"
  build/roller-rustc --run examples/roller/play.txt --wav "$O/vk.wav" > "$O/vk-sw.txt" || fail "roller: exit status not 0"
  [ ! -f "$O/vk.wav" ] || cp "$O/vk.wav" "$O/vk-sw.wav"
  run_vk build/rollervk-rustc "$O/vk-rustc.txt" || fail "rollervk: exit status not 0 (see $O/vk-rustc.txt.log)"
  run_vk build/rollervk-rustc "$O/vk-again.txt" || true
  cmp -s "$O/vk-rustc.txt" "$O/vk-again.txt" || fail "rollervk: two runs differ"
  [ "$(no_pixels "$O/vk-sw.txt")" = "$(no_pixels "$O/vk-rustc.txt")" ] || fail "rollervk: its text is not roller's"
  cmp -s "$O/vk-sw.wav" "$O/vk.wav" || fail "rollervk: its sound is not roller's"
  echo "== rollervk: $(tail -1 "$O/vk-rustc.txt")"

  # Pictures. picturesvk says after each frame how many of its pixels differ from the software renderer's. With one sample a pixel
  # the 2D page (1) has none, and the 3D page (2) under two hundred, all on its sphere, which wears no picture (fang's shader rounds
  # its light differently); pictures on shapes read the same picture pixel in both. With 4 samples (the default) 3D edges are smoothed.
  [ -x build/picturesvk-rustc ] || { echo "missing build/picturesvk-rustc" >&2; exit 1; }
  build/pictures-rustc --run examples/pictures/play.txt > "$O/pictures-sw.txt" || fail "pictures: exit status not 0"
  for samples in 1 4; do
    FANG_VK_MSAA=$samples build/picturesvk-rustc --run examples/pictures/play.txt > "$O/picturesvk-$samples.txt" 2> "$O/picturesvk-$samples.log" || fail "picturesvk: exit status not 0 (see $O/picturesvk-$samples.log)"
    [ "$(no_pixels "$O/pictures-sw.txt")" = "$(no_pixels "$O/picturesvk-$samples.txt")" ] || fail "picturesvk: its text is not pictures'"
    worst() { sed -n "s/^differs frame=[0-9]* page=$1 pixels=//p" "$O/picturesvk-$samples.log" | sort -n | tail -1; }
    two=$(worst 1); three=$(worst 2)
    echo "== picturesvk, $samples sample(s) a pixel: at most $two pixels of 57600 differ on the 2D page, $three on the 3D page"
    [ "$two" = 0 ] || fail "picturesvk: the 2D page differs from software"
    if [ $samples = 1 ]; then limit=250; else limit=1500; fi
    [ -n "$three" ] && [ "$three" -le $limit ] || fail "picturesvk: the 3D page differs from software in more than $limit pixels"
  done

  # Vulkan: starlanelib's game again.
  [ -x build/starlanevk-rustc ] || { echo "missing build/starlanevk-rustc" >&2; exit 1; }
  rm -f "$O/starlane-vk.wav" "$O/starlane-sw.wav" "$O/starlane-vk2.wav"
  build/starlane-rustc --run examples/starlane/play.txt --wav "$O/starlane-vk.wav" > "$O/starlane-sw.txt" || fail "starlane: exit status not 0"
  [ ! -f "$O/starlane-vk.wav" ] || cp "$O/starlane-vk.wav" "$O/starlane-sw.wav"
  build/starlanevk-rustc --run examples/starlane/play.txt --wav "$O/starlane-vk.wav" > "$O/starlanevk-rustc.txt" 2> "$O/starlanevk-rustc.txt.log" || fail "starlanevk: exit status not 0 (see $O/starlanevk-rustc.txt.log)"
  build/starlanevk-rustc --run examples/starlane/play.txt --wav "$O/starlane-vk.wav" > "$O/starlanevk-again.txt" 2> "$O/starlanevk-again.txt.log" || true
  cmp -s "$O/starlanevk-rustc.txt" "$O/starlanevk-again.txt" || fail "starlanevk: two runs differ"
  [ "$(no_pixels "$O/starlane-sw.txt")" = "$(no_pixels "$O/starlanevk-rustc.txt")" ] || fail "starlanevk: its text is not starlane's"
  cmp -s "$O/starlane-sw.wav" "$O/starlane-vk.wav" || fail "starlanevk: its sound is not starlane's"
  echo "== starlanevk: $(tail -1 "$O/starlanevk-rustc.txt")"
fi

if [ $RATTLE_TOO = 1 ]; then
  build_rattle dev
  build_rattle o3 -O3
  for v in dev o3; do
    for ex in $EXAMPLES; do
      run build/$ex-rattle-$v $ex "$O/$ex-$v.txt" || fail "$ex ($v): exit status not 0"
      if cmp -s "$O/$ex-rustc.txt" "$O/$ex-$v.txt"; then
        echo "$ex: $v text identical to rustc"
      else
        fail "$ex: $v text differs from rustc"
        diff "$O/$ex-rustc.txt" "$O/$ex-$v.txt" | head -20 >&2 || true
      fi
    done
  done
  if [ $VK = 1 ]; then
    for v in dev o3; do
      if [ $v = o3 ]; then TARGET=rollervk bash tools/build-vk.sh -O3; bin=build/rollervk-o3
      else TARGET=rollervk bash tools/build-vk.sh; bin=build/rollervk; fi
      run_vk $bin "$O/vk-$v.txt" || fail "rollervk ($v): exit status not 0"
      if [ "$(no_pixels "$O/vk-sw.txt")" = "$(no_pixels "$O/vk-$v.txt")" ]; then
        echo "rollervk: $v text identical to roller's"
      else
        fail "rollervk: $v text differs from roller's"
      fi
      if [ $v = o3 ]; then TARGET=starlanevk bash tools/build-vk.sh -O3; sbin=build/starlanevk-o3
      else TARGET=starlanevk bash tools/build-vk.sh; sbin=build/starlanevk; fi
      "$sbin" --run examples/starlane/play.txt --wav "$O/starlane-vk.wav" > "$O/starlanevk-$v.txt" 2> "$O/starlanevk-$v.txt.log" || fail "starlanevk ($v): exit status not 0"
      if [ "$(no_pixels "$O/starlane-sw.txt")" = "$(no_pixels "$O/starlanevk-$v.txt")" ]; then
        echo "starlanevk: $v text identical to starlane's"
      else
        fail "starlanevk: $v text differs from starlane's"
      fi
    done
  fi
fi

if [ $status = 0 ]; then echo "OK"; else echo "FAILED" >&2; fi
exit $status
