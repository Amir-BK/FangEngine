#!/bin/bash
# Builds the engine and its examples with the Rattle compiler (inside the "rattle" WSL distro).
# Usage (from Windows): wsl -d rattle -u root -- bash /mnt/d/Rattlesnake/tools/build.sh [extra rattle flags]
# RATTLE=path picks the compiler (default: the bootstrap's final build/rattle).
# Output: build/asteroids and build/demo
set -euo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
R=/root/rattle/rattle
RATTLE=${RATTLE:-$R/build/rattle}
LIBS="core os access heap global alloc std"

cd "$R"
if [ ! -f bazel-bin/library/std/std.rti ]; then
  bazel build --output_groups=code //library/{core,os,access,heap,global,alloc,std}
fi

# Build from a copy on the Linux filesystem: faster, and keeps compiler caches off the Windows mount.
rm -rf /root/game && mkdir -p /root/game "$P/build"
cp -r "$P/fang" "$P/examples" /root/game/
for ex in asteroids demo; do
  "$RATTLE" build --unproved --crate-name $ex --output /root/game/$ex \
    --library-crates core,os,access,heap,global,alloc,std \
    $(for c in $LIBS; do echo $c=bazel-bin/library/$c/$c.rti; done) \
    "$@" \
    fang=/root/game/fang/src/lib.rs,core,std \
    $ex=/root/game/examples/$ex/src/main.rs,core,std,fang
  cp /root/game/$ex "$P/build/$ex"
done
ls -l "$P/build/asteroids" "$P/build/demo"
