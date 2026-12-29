#!/bin/bash
# Proves memory safety of Fang and every example with Rattle's Bazel rules and copies the verified
# executables to build/<name>-proved.   Run inside WSL (as root):  bash tools/prove.sh [crate ...]
#   RATTLE_REPO  a checkout of github.com/anthropics/rattle (default /root/rattle)
#   PROOF_DIR    scratch workspace (default /root/fangproof-shared); all checkouts use it, one after another
# With no arguments it proves everything; otherwise only the named binaries (and what they depend on).
set -uo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
REPO=${RATTLE_REPO:-/root/rattle}
R=${PROOF_DIR:-/root/fangproof-shared}
LIBS="worldgen gamerules_rs survival worldlib flightlib rollerlib pictureslib starlanelib"
BINS="asteroids echocheck demo world worldcheck worldbench radiance flightcheck flightview aircheck walkcheck manycheck carcheck bikecheck housecheck furnishcheck towncheck plantcheck streetcheck treecheck eztreecheck survivalcheck npccheck editcheck rattlibcheck bricks roller pictures skyhop starlane gallery invaders jumper snake hear"
[ $# -gt 0 ] && BINS="$*"

# One proof at a time for this workspace, shared by all checkouts (a Bazel output base takes about 8 GB and a cold build, so there
# is not one per checkout). Held until the script ends; bazel gets fd 9 closed, or its server would keep the lock.
exec 9> "/tmp/fang-proof-$(printf %s "$R" | sha1sum | cut -c1-12).lock"
flock -n 9 || { echo "waiting for another proof run in $R"; flock -w 3600 9 || { echo "error: $R is still locked after 60 min" >&2; exit 1; }; }
rm -rf "$R" && mkdir -p "$R/fang" "$R/examples" && cd "$R" || exit 1
cp -r "$P/fang/src" fang/src
. "$P/tools/crates.sh"   # every crate is under examples/ here, those of world/ too
cp "$REPO/rattle/tests/outside/.bazelrc" . 2>/dev/null || true
sed -i "s|\.\./\.\.|$REPO/rattle|g" .bazelrc 2>/dev/null || true
cp "$REPO/rattle/.bazelversion" . 2>/dev/null || true
cat > MODULE.bazel <<M
bazel_dep(name = "rattle")
local_path_override(module_name = "rattle", path = "$REPO/rattle")
M
touch BUILD.bazel
cat > fang/BUILD.bazel <<'B'
load("@rattle//bazel:rules.bzl", "rattle_library")
rattle_library(
    name = "fang",
    deps = ["@rattle//library/std"],
    visibility = ["//visibility:public"],
)
B
# rattlib is beside fang, not under examples
mkdir -p rattlib && cp -r "$P/rattlib/src" rattlib/src
cat > rattlib/BUILD.bazel <<'B'
load("@rattle//bazel:rules.bzl", "rattle_library")
rattle_library(
    name = "rattlib",
    deps = ["@rattle//library/std", "//fang"],
    visibility = ["//visibility:public"],
)
B
# so is fangsynth
mkdir -p fangsynth && cp -r "$P/fangsynth/src" fangsynth/src
cat > fangsynth/BUILD.bazel <<'B'
load("@rattle//bazel:rules.bzl", "rattle_library")
rattle_library(
    name = "fangsynth",
    deps = ["@rattle//library/std", "//fang"],
    visibility = ["//visibility:public"],
)
B
# and fangecho
mkdir -p fangecho && cp -r "$P/fangecho/src" fangecho/src
sed 's/fangsynth/fangecho/' fangsynth/BUILD.bazel > fangecho/BUILD.bazel
for lib in $LIBS; do
  D=""; case $lib in rollerlib|pictureslib|starlanelib) D=', "//rattlib"';; worldlib) D=', "//examples/worldgen", "//examples/flightlib", "//examples/survival"';; survival) D=', "//examples/gamerules_rs"';; esac
  K=""; [ $lib = worldlib ] && K="const_eval = True,"   # its constants hold structs with a &str, as in build-server.sh
  mkdir -p "examples/$lib" && cp -r "$P/$(crate_dir $lib)/src" "examples/$lib/src"
  cat > "examples/$lib/BUILD.bazel" <<B
load("@rattle//bazel:rules.bzl", "rattle_library")
rattle_library(
    name = "$lib",
    deps = ["@rattle//library/std", "//fang"$D],
    visibility = ["//visibility:public"],
    $K
)
B
done
TARGETS="//fang //rattlib //fangsynth //fangecho"
for ex in $LIBS; do TARGETS="$TARGETS //examples/$ex"; done
for ex in $BINS; do
  D=""; case $ex in echocheck) D=", \"//fangecho\"";; hear) D=", \"//rattlib\", \"//fangsynth\", \"//examples/worldgen\", \"//examples/worldlib\", \"//examples/flightlib\", \"//examples/survival\"";; rattlibcheck|bricks|skyhop|gallery|invaders|jumper|snake) D=", \"//rattlib\"";; roller) D=", \"//rattlib\", \"//examples/rollerlib\"";; pictures) D=", \"//rattlib\", \"//examples/pictureslib\"";; starlane) D=", \"//rattlib\", \"//examples/starlanelib\"";; walkcheck|manycheck|carcheck|bikecheck|housecheck|furnishcheck|towncheck|plantcheck|streetcheck|treecheck|eztreecheck|survivalcheck|npccheck|editcheck) D=", \"//examples/worldgen\", \"//examples/worldlib\", \"//examples/flightlib\", \"//examples/survival\"";; flight*) D=", \"//examples/flightlib\"";; world) D=", \"//examples/worldgen\", \"//examples/worldlib\", \"//examples/flightlib\", \"//examples/survival\"";; aircheck) D=", \"//examples/worldgen\", \"//examples/worldlib\", \"//examples/flightlib\", \"//examples/survival\"";; world*) D=", \"//examples/worldgen\"";; esac
  mkdir -p "examples/$ex" && cp -r "$P/$(crate_dir $ex)/src" "examples/$ex/src"
  cat > "examples/$ex/BUILD.bazel" <<B
load("@rattle//bazel:rules.bzl", "rattle_binary")
rattle_binary(
    name = "$ex",
    deps = ["@rattle//library/std", "//fang"$D],
)
B
  TARGETS="$TARGETS //examples/$ex"
done
START=$(date +%s)
bazel build -k $TARGETS 9>&- 2>&1 | grep -v -E '^\s+bazel-bin|^\[' | tail -60
STATUS=${PIPESTATUS[0]}
END=$(date +%s)
echo "bazel build exit status: $STATUS; wall time: $((END - START)) s"
mkdir -p "$P/build"
for ex in $BINS; do
  f=bazel-bin/examples/$ex/$ex
  # after a failure a file may be left from an earlier run: ask again for this one alone
  if [ $STATUS != 0 ] && ! bazel build "//examples/$ex" > /dev/null 2>&1; then echo "NOT PROVED: $ex"; continue; fi
  if [ -f "$f" ]; then cp -f "$f" "$P/build/$ex-proved" && echo "proved: build/$ex-proved"; else echo "NOT PROVED: $ex"; fi
done
exit $STATUS
