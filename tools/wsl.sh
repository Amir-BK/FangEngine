#!/bin/bash
# Runs a script of THIS checkout (the main one or any git worktree) inside the WSL distro, from Git Bash on Windows.
# Usage: bash tools/wsl.sh [NAME=value ...] tools/some-script.sh [arguments]
#   bash tools/wsl.sh tools/build-vk-rustc.sh
#   bash tools/wsl.sh EXAMPLES=aircheck tools/build-rustc.sh
# Runs in a login shell with the pinned rustc toolchain. The path is this checkout's, so two checkouts never build into each other's build/ folder. Arguments must not contain spaces.
[ "$1" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
set -e
cd "$(dirname "$0")/.."
W=$(pwd -W 2>/dev/null || pwd)
case "$W" in
  [A-Za-z]:*) d=$(echo "${W:0:1}" | tr 'A-Z' 'a-z'); W="/mnt/$d${W:2}" ;;
esac
envs=()
while [ $# -gt 0 ] && [[ "$1" == *=* ]]; do envs+=("$1"); shift; done
s=$1; shift
export MSYS_NO_PATHCONV=1
# what loads the machine waits while a timed comparison runs (tools/quiet-timing.sh)
case "$s" in tools/build-*|tools/prove*|tools/check-*) wsl -d rattle -u root -- bash "$W/tools/quiet-gate.sh" < /dev/null || true ;; esac
exec wsl -d rattle -u root -- env RUSTUP_TOOLCHAIN=nightly-2026-08-15 "${envs[@]}" bash -l "$W/$s" "$@"
