#!/bin/bash
# Proves and builds the multiplayer server (world/worldserver) and the crates it is made of, with Rattle's Bazel rules. Linux; from
# Git Bash through tools/wsl.sh.
#   bash tools/build-server.sh              the full proof and the optimised binary, to build/worldserver; exit status 0 means a verdict
#   bash tools/build-server.sh dev [CRATE]  only checks again what has changed, no verdict (all crates, or one)
# There is no build without proofs, on purpose: plain Rattle checks no index at run time, because the proof is the check.
#   RATTLE_REPO  a checkout of github.com/anthropics/rattle (default /root/rattle)
#   SERVER_DIR   scratch workspace (default /root/serverproof-shared), kept between runs and used by all checkouts, one after another
[ "${1:-}" = "--help" ] && { sed -n '2,8p' "$0"; exit 0; }
set -uo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
REPO=${RATTLE_REPO:-/root/rattle}
W=${SERVER_DIR:-/root/serverproof-shared}
CRATES="wire gamerules areas gate minds netcheck worldserver"
MODE=${1:-build}
case "$MODE" in build | dev) ;; *) echo "usage: build-server.sh [dev [CRATE]]" >&2; exit 2 ;; esac
NOISE='^\[|^INFO|^Loading|^Analyzing|^Computing|^Starting|^Use --|^$|^WARNING: Build option'
# One at a time for this workspace, as in prove-rules.sh. (Bazel gets fd 9 closed, or its server would keep the lock.)
exec 9> "/tmp/fang-proof-$(printf %s "$W" | sha1sum | cut -c1-12).lock"
flock -n 9 || { echo "waiting for another run in $W"; flock -w 3600 9 || { echo "error: $W is still locked after 60 min" >&2; exit 1; }; }
mkdir -p "$W/world" "$P/build" && cd "$W" || exit 1
if [ ! -f MODULE.bazel ]; then
  cp "$REPO/rattle/tests/outside/.bazelrc" . && sed -i "s|\.\./\.\.|$REPO/rattle|g" .bazelrc
  cp "$REPO/rattle/.bazelversion" .
  printf 'bazel_dep(name = "rattle")\nlocal_path_override(module_name = "rattle", path = "%s/rattle")\n' "$REPO" > MODULE.bazel
  touch BUILD.bazel
fi
for c in $CRATES; do rm -rf "world/$c" && cp -r "$P/world/$c" "world/$c"; done
# the ground, the walls and the step on foot: crates in the Rust dialect, whose build files are made here, as in prove.sh (every one under
# examples/). They are proved with the rest: memory safety. worldlib has const_eval: its table of the console's commands is a constant of
# structs with a &str, whose layout is in another crate (the same in prove.sh).
lib() { printf 'load("@rattle//bazel:rules.bzl", "rattle_library")\nrattle_library(name = "%s", deps = ["@rattle//library/std"%s]%s, visibility = ["//visibility:public"])\n' "$1" "$2" "${3:-}"; }
rm -rf fang examples && mkdir -p fang examples && cp -r "$P/fang/src" fang/src && lib fang "" > fang/BUILD.bazel
for c in worldgen gamerules_rs survival flightlib worldlib; do
  D=', "//fang"'; [ $c = survival ] && D=', "//fang", "//examples/gamerules_rs"'; [ $c = worldlib ] && D=', "//fang", "//examples/worldgen", "//examples/flightlib", "//examples/survival"'
  K=""; [ $c = worldlib ] && K=', const_eval = True'
  mkdir -p examples/$c && cp -r "$P/world/$c/src" examples/$c/src && lib $c "$D" "$K" > examples/$c/BUILD.bazel
done
# What a verdict may leave out or assume has to be listed in a crate's Bazel file (the compiler refuses an axiom that is not), so nothing of
# the kind may stand there: no `proved`, `unproved`, `axioms`, and no foreign code, which comes with axioms.
for c in $CRATES; do
  if grep -HnE 'proved|axioms|cc_deps|rust_deps' "world/$c/BUILD.bazel"; then echo "FAIL: the server is proved whole, with nothing assumed; a crate's file asks for something else (above)" >&2; exit 1; fi
done
START=$(date +%s)
STATUS=0
if [ "$MODE" = dev ]; then
  for c in ${2:-$CRATES}; do
    bazel run "//world/$c:$c.dev" 9>&- 2>&1 | grep -v -E "$NOISE|^Target|^ *bazel-bin" | cut -c1-600 | tail -"${LINES_MAX:-80}"
    [ "${PIPESTATUS[0]}" = 0 ] || STATUS=1
  done
else
  bazel build $(for c in $CRATES; do echo "//world/$c"; done) 9>&- 2>&1 | grep -v -E "$NOISE|^Target|^ *bazel-bin" | cut -c1-600 | tail -"${LINES_MAX:-80}"
  STATUS=${PIPESTATUS[0]}
  for b in worldserver netcheck; do
    rm -f "$P/build/$b"
    [ $STATUS = 0 ] || continue
    # only the verdict step writes NAME.verdict: an unproved build would give another file
    cmp "bazel-bin/world/$b/$b" "bazel-bin/world/$b/$b.verdict" || { echo "FAIL $b is not what the verdict gave"; STATUS=1; continue; }
    cp -f "bazel-bin/world/$b/$b" "$P/build/$b" && chmod 755 "$P/build/$b" && echo "PROVED build/$b, $(stat -c %s "$P/build/$b") bytes, no axioms"
  done
fi
echo "exit status: $STATUS; $(($(date +%s) - START)) s"
exit $STATUS
