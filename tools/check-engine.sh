#!/bin/bash
# Checks that the engine stands without the world: a copy that has no world/ builds every engine crate and every program in examples/ (rustc, no warnings),
# no engine crate or example uses a crate of the world, and no file still names one of the world's crates under examples/.
# Usage (Linux; from Git Bash through tools/wsl.sh): bash tools/check-engine.sh     about 10 s; the build's output is in build/engine.txt
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
. tools/crates.sh
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
ENGINE="fang fangvk fangsound fangsynth fangecho fangnet fangray rattlib rattlib-vk"
mkdir -p build
rc=0
pass() { echo "PASS $1"; }
fail() { echo "FAIL $1"; rc=1; }

# 1. nothing in the engine or in examples/ uses the world
bad=$(grep -rnE --include='*.rs' '^[^/]*\b(worldgen|worldlib|flightlib|survival)::' $(for c in $ENGINE; do echo $c/src; done))
[ -z "$bad" ] && pass "no engine crate uses the world" || { fail "engine crates use the world:"; echo "$bad" | head -5; }
bad=""
for d in examples/*/; do n=$(basename "$d"); ! uses_world "$n" || bad="$bad $n"; done
[ -z "$bad" ] && pass "no example uses the world" || fail "these use the world and belong in world/ (git mv examples/NAME world/NAME):$bad"

# 2. old paths. The copies that the Rattle builds and the proofs work from do have every crate under examples/ (tools/crates.sh)
names=$(ls -d world/*/ | sed 's#world/##; s#/##' | paste -sd'|')
old="(?<!\\\$W/)(?<!//)examples/($names)\\b|[\"']examples[\"'], *[\"']($names)[\"']"   # the second: a path joined from its parts
bad=$(grep -rnP "$old" $ENGINE examples world tools docs sounds bridge .claude/launch.json ./*.md --exclude-dir=node_modules --exclude-dir=build |
  grep -vE '^tools/build-vk\.sh:[0-9]+:root_|^tools/crates\.sh:|^docs/design/world-folder\.md:')
[ -z "$bad" ] && pass "no file names a crate of the world under examples/" || { fail "old paths (world/NAME now):"; echo "$bad" | cut -c1-160 | head -20; }

# 3. the build, from a copy without world/
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
cp -r $ENGINE examples tools "$W/"
plain=""; lib=""; ray=""
for m in examples/*/src/main.rs; do
  n=$(basename "${m%/src/main.rs}")
  if grep -rq '\bfangray::' "examples/$n/src"; then ray="$ray $n"
  elif grep -rqE '\brattlib(_vk)?::' "examples/$n/src"; then lib="$lib $n"; else plain="$plain $n"; fi
done
build() {
  cd "$W" && EXAMPLES="$plain" bash tools/build-rustc.sh && EXAMPLES="$lib" bash tools/build-rattlib.sh &&
    rustc --edition 2021 -O -A dead_code -D warnings --crate-type rlib --crate-name fangsynth -L dependency=build --extern fang=build/libfang.rlib -o build/libfangsynth.rlib fangsynth/src/lib.rs &&
    mkdir -p build/ray && R="rustc --edition 2021 -D warnings -L dependency=build/ray --emit=metadata" &&
    $R -A dead_code --crate-type rlib --crate-name fang -o build/ray/libfang.rmeta fang/src/lib.rs &&
    $R -A dead_code --crate-type rlib --crate-name fangvk --extern fang=build/ray/libfang.rmeta -o build/ray/libfangvk.rmeta fangvk/src/lib.rs &&
    $R -A dead_code --crate-type rlib --crate-name fangray --extern fang=build/ray/libfang.rmeta --extern fangvk=build/ray/libfangvk.rmeta -o build/ray/libfangray.rmeta fangray/src/lib.rs &&
    for n in $ray; do $R -A dead_code --crate-name "$n" --extern fang=build/ray/libfang.rmeta --extern fangvk=build/ray/libfangvk.rmeta --extern fangray=build/ray/libfangray.rmeta -o "build/ray/$n.rmeta" "examples/$n/src/main.rs" || return 1; done
}
if (build) > build/engine.txt 2>&1; then pass "built without world/:$plain$lib$ray"; else fail "build without world/ (build/engine.txt):"; grep -m3 -A6 '^error' build/engine.txt; fi
exit $rc
