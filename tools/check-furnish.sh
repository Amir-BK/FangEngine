#!/bin/bash
# Checks the furniture placer over 1000 seeds of each kind of house at three sizes, and that the near and far forms of shelves, lamps and sets look as one (world/furnishcheck), built with rustc; about 80 s.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-furnish.sh [--no-build] [SEEDS]
#   The twelve kinds and sizes do not depend on each other: JOBS of them (default 6) run at a time. Texts: build/furnish/KIND-SIZE.txt.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
mkdir -p build/furnish
if [ "$1" = "--no-build" ]; then shift
else EXAMPLES=furnishcheck bash tools/build-rustc.sh > build/furnish/build.txt 2>&1 || { tail -20 build/furnish/build.txt; echo "FAIL build"; exit 1; }
fi
rm -f build/furnish/[0-9]-[0-9].txt
build/furnishcheck-rustc forms > build/furnish/forms.txt 2>&1 & forms=$!
printf '%s\n' {3,2,1,0}-{2,1,0} | xargs -P "${JOBS:-6}" -I{} bash -c 'build/furnishcheck-rustc "$1" "${2%-*}" "${2#*-}" > "build/furnish/$2.txt" 2>&1' _ "${1:-1000}" {}
rc=0
wait $forms || { grep -v '^PASS' build/furnish/forms.txt; echo "FAIL forms"; rc=1; }
for f in {0,1,2,3}-{0,1,2}; do
  grep -v '^PASS\|^ALL PASS' build/furnish/$f.txt
  grep -q '^ALL PASS' build/furnish/$f.txt || { echo "FAIL part $f"; rc=1; }
done
[ $rc = 0 ] && echo "ALL PASS"
exit $rc
