#!/bin/bash
# The poses of the player's hands (worldlib's rig.rs, strikes.rs), built with rustc, Rattle and Rattle -O3: every weapon held, aimed, loaded and swung at every pace and way of looking keeps within the joints' limits.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-poses.sh     about 20 s
#   The outputs, with the worst of every weapon, are left in build/poses-{rustc,rattle,o3}.txt and must be the same. Pictures: tools/pose-sheet.sh.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build
rm -f build/posecheck build/posecheck-o3 build/posecheck-rustc   # a build that fails must not pass on the last binary
export EXAMPLES=posecheck
(bash tools/build-rustc.sh && bash tools/build.sh && OUT_SUFFIX=-o3 bash tools/build.sh -O3) > build/poses-build.txt 2>&1 || { tail -20 build/poses-build.txt; echo "FAIL build"; exit 1; }
build/posecheck-rustc > build/poses-rustc.txt 2>&1 & a=$!
build/posecheck > build/poses-rattle.txt 2>&1 & b=$!
build/posecheck-o3 > build/poses-o3.txt 2>&1 & c=$!
rc=0
for p in "rustc $a" "rattle $b" "o3 $c"; do
  set -- $p
  if wait $2 && grep -q "^ALL PASS" build/poses-$1.txt; then echo "PASS posecheck $1"; else echo "FAIL posecheck $1"; tail -3 build/poses-$1.txt; rc=1; fi
done
for n in rattle o3; do
  if cmp -s build/poses-rustc.txt build/poses-$n.txt; then echo "PASS same text: rustc, $n"; else echo "FAIL the text of $n differs from rustc's:"; diff build/poses-rustc.txt build/poses-$n.txt | head -6; rc=1; fi
done
exit $rc
