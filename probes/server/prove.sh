#!/bin/bash
# The spike's server with its proofs, in a scratch workspace of its own. Inside WSL, as root:  bash probes/server/prove.sh [dev]
#   (nothing)  the full proof and the optimised binary, to build/spike-server; exit status 0 means a verdict
#   dev        only checks again what changed, no verdict
# Then: a FROM scratch image from Dockerfile with that file as `server`, and  node clients.mjs 3020
set -uo pipefail
P=$(cd "$(dirname "$0")" && pwd)
REPO=${RATTLE_REPO:-/root/rattle}
W=${SPIKE_DIR:-/root/netspike-scratch}
mkdir -p "$W" && cd "$W" || exit 1
if [ ! -f MODULE.bazel ]; then
  cp "$REPO/rattle/tests/outside/.bazelrc" . && sed -i "s|\.\./\.\.|$REPO/rattle|g" .bazelrc
  cp "$REPO/rattle/.bazelversion" .
  printf 'bazel_dep(name = "rattle")\nlocal_path_override(module_name = "rattle", path = "%s/rattle")\n' "$REPO" > MODULE.bazel
  touch BUILD.bazel
fi
rm -rf door server && cp -r "$P/door" "$P/server" .
if [ "${1:-}" = dev ]; then
  bazel run //door:door.dev && bazel run //server:server.dev
else
  bazel build //server && mkdir -p "$P/../../build" && cp -f bazel-bin/server/server "$P/../../build/spike-server"
fi
