#!/bin/bash
# Proves the integer rules kernel (examples/rules) with Rattle's Bazel rules and prints the verdict.
# Run inside WSL (as root):  bash tools/prove-rules.sh [build | dev | only PREFIX | probes]
#   RATTLE_REPO  a checkout of github.com/anthropics/rattle (default /root/rattle)
#   RULES_DIR    scratch workspace (default /root/rulesproof-shared); kept between runs so that `dev` is incremental, and used by
#                all checkouts, one run after another
# Modes:
#   build (default)  the full proof of the library and of the demo binary; exit status 0 means a verdict
#   dev              incremental re-check of the library, no verdict (`bazel run //examples/rules:rules.dev`)
#   only PREFIX      the same, for the functions whose name starts with PREFIX
#   probes           a Rust-dialect (.rs) program calls the kernel: the good one must build, the bad one must be refused
set -uo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
REPO=${RATTLE_REPO:-/root/rattle}
R=${RULES_DIR:-/root/rulesproof-shared}
MODE=${1:-build}
NOISE='^\[|^INFO|^Loading|^Analyzing|^Computing|^Starting|^Use --|^$'
# One proof at a time for this workspace, shared by all checkouts (a Bazel output base takes about 8 GB and a cold build, so there
# is not one per checkout). Held until the script ends; bazel gets fd 9 closed, or its server would keep the lock.
exec 9> "/tmp/fang-proof-$(printf %s "$R" | sha1sum | cut -c1-12).lock"
flock -n 9 || { echo "waiting for another proof run in $R"; flock -w 3600 9 || { echo "error: $R is still locked after 60 min" >&2; exit 1; }; }
mkdir -p "$R/examples" && cd "$R" || exit 1
if [ ! -f MODULE.bazel ]; then
  cp "$REPO/rattle/tests/outside/.bazelrc" . 2>/dev/null || true
  sed -i "s|\.\./\.\.|$REPO/rattle|g" .bazelrc 2>/dev/null || true
  cp "$REPO/rattle/.bazelversion" . 2>/dev/null || true
  cat > MODULE.bazel <<M
bazel_dep(name = "rattle")
local_path_override(module_name = "rattle", path = "$REPO/rattle")
M
  touch BUILD.bazel
fi
rm -rf examples/rules && cp -r "$P/examples/rules" examples/rules
START=$(date +%s)
STATUS=0
case "$MODE" in
  build)
    bazel build //examples/rules:rules //examples/rules/app:rules_demo 9>&- 2>&1 | grep -v -E "^\s+bazel-bin|$NOISE" | tail -${LINES_MAX:-60}
    STATUS=${PIPESTATUS[0]}
    if [ $STATUS -eq 0 ]; then
      A=bazel-bin/examples/rules/app/rules_demo.verdict.axioms
      if [ -s "$A" ]; then echo "axioms the verdict rests on:"; cat "$A"; else echo "axioms the verdict rests on: none"; fi
      echo "VERDICT: the library and the demo binary are proved; no goal is open, no module is unproved."
      echo "--- the verified demo binary:"; bazel-bin/examples/rules/app/rules_demo 9>&-
    else
      echo "NO VERDICT: the proof failed (see the goals above)"
    fi ;;
  dev)
    bazel run //examples/rules:rules.dev 9>&- 2>&1 | grep -v -E "$NOISE" | tail -${LINES_MAX:-80}
    STATUS=${PIPESTATUS[0]} ;;
  only)
    bazel run //examples/rules:rules.dev -- --only "$2" 9>&- 2>&1 | grep -v -E "$NOISE" | tail -${LINES_MAX:-80}
    STATUS=${PIPESTATUS[0]} ;;
  probes)
    bazel build //examples/rules/probe/good:probe_good 9>&- 2>&1 | grep -v -E "$NOISE" | tail -5
    echo "good probe exit status: ${PIPESTATUS[0]} (expected 0)"
    bazel build //examples/rules/probe/bad:probe_bad 9>&- 2>&1 | grep -E "^error|goal " | cut -c1-200
    echo "bad probe exit status: ${PIPESTATUS[0]} (expected nonzero)"
    bazel build //examples/rules/probe/no_proofs_step:probe_no_proofs_step 9>&- 2>&1 | grep -v -E "$NOISE" | tail -3
    echo "no-proofs probe calling only step/spawn exit status: ${PIPESTATUS[0]} (expected 0)"
    bazel build //examples/rules/probe/no_proofs_kill:probe_no_proofs_kill 9>&- 2>&1 | grep -E "^error|goal " | cut -c1-200
    echo "no-proofs probe calling kill exit status: ${PIPESTATUS[0]} (expected nonzero)" ;;
esac
END=$(date +%s)
echo "mode=$MODE exit status: $STATUS; wall time: $((END - START)) s"
exit $STATUS
