#!/bin/bash
# The spike's question about the world: a proved .rt program (walk/) that calls worldlib, against the same steps built by rustc.
# Inside WSL, as root, after prove.sh:  bash probes/server/world.sh [promise | push_out | walk]
set -uo pipefail
P=$(cd "$(dirname "$0")" && pwd); R=$(cd "$P/../.." && pwd); W=${SPIKE_DIR:-/root/netspike-scratch}
cd "$W" || exit 1
case "${1:-walk}" in
  promise) rm -rf promise && cp -r "$P/promise" . && bazel run //promise:promise.dev ;;
  push_out) for c in float maybe_nan whole; do rm -rf $c && cp -r "$P/push_out/$c" . && bazel run //$c:$c.dev 2>&1 | grep -E "goal |passes"; done ;;
  walk)
    rm -rf fang examples walk && mkdir -p fang examples && cp -r "$R/fang/src" fang/src && cp -r "$P/walk" .
    lib() { printf 'load("@rattle//bazel:rules.bzl", "rattle_library")\nrattle_library(name = "%s", deps = ["@rattle//library/std"%s], visibility = ["//visibility:public"])\n' "$1" "$2"; }
    lib fang "" > fang/BUILD.bazel
    for c in worldgen survival flightlib worldlib; do
      D=', "//fang"'; [ $c = worldlib ] && D=', "//fang", "//examples/worldgen", "//examples/flightlib", "//examples/survival"'
      mkdir examples/$c && cp -r "$R/world/$c/src" examples/$c/src && lib $c "$D" > examples/$c/BUILD.bazel
    done
    S=$(date +%s); bazel build //walk 2>&1 | grep -E "^error|goal |ERROR|completed|-->" | cut -c1-300 | tail -30; echo "bazel ${PIPESTATUS[0]}, $(( $(date +%s) - S )) s"
    [ -x bazel-bin/walk/walk ] && ls -l bazel-bin/walk/walk && bazel-bin/walk/walk ;;
esac
