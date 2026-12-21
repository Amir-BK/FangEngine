#!/bin/bash
# Runs the Vulkan world example (build/worldvk-o3) on Linux (the WSL distro), so that nobody has to remember the environment.
# Usage: bash tools/run-worldvk.sh [--gpu] [--window|--headless] [NAME=value ...] [-- more arguments for worldvk]
#   --gpu      the real GPU through Mesa's Vulkan-on-D3D12 driver (dzn, in /opt/mesa-dzn): sets VK_ICD_FILENAMES and LD_LIBRARY_PATH.
#              Without it the default driver is used (Mesa llvmpipe, on the CPU). dzn is experimental.
#   --window   a window on the X server (a WSL window shows up on the Windows desktop) instead of the FANG protocol on stdout.
#   --headless  implies --window, with FANG_VK_HEADLESS=1: the window is created but never mapped, so nothing shows on the desktop (use it for
#              every test run). The surface, swapchain, presents, FANG_VK_SCRIPT, FANG_VK_CAPTURE and FANG_VK_RESIZE work as for a visible window.
#   NAME=value extra environment for the run, for instance FANG_VK_VSYNC=0 FANG_VK_FRAMES=600 FANG_VK_VALIDATE=1 (see fangvk/README.md).
#   BIN=path   (environment) another binary, e.g. BIN=build/worldvk-rustc.
# Without --window the program speaks the FANG protocol on stdin and stdout, so run it from the bridge (see bridge/README.md), not on a
# terminal. In a window: arrows or WASD, Shift, Ctrl, Space, Enter, X, C, Q, E, O (the onslaught mode), T (organic towns), - and + (or [ and ]), the right mouse button held plus motion = look, the wheel; Escape or closing the
# window ends it. FANG_HORDE=n starts the onslaught mode with n zombies (press O); see fangvk/README.md.
set -eo pipefail
P=$(cd "$(dirname "$0")/.." && pwd)
GPU=0
args=()
envs=()
while [ $# -gt 0 ]; do
  case $1 in
    --gpu) GPU=1 ;;
    --window) args+=(--window) ;;
    --headless) args+=(--window); envs+=("FANG_VK_HEADLESS=1") ;;
    --) shift; args+=("$@"); break ;;
    *=*) envs+=("$1") ;;
    *) echo "usage: run-worldvk.sh [--gpu] [--window|--headless] [NAME=value ...] [-- args]" >&2; exit 2 ;;
  esac
  shift
done
if [ $GPU = 1 ]; then
  ICD=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json
  [ -f "$ICD" ] || { echo "error: the dzn driver is not installed ($ICD)" >&2; exit 1; }
  envs+=("VK_ICD_FILENAMES=$ICD" "LD_LIBRARY_PATH=/usr/lib/wsl/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}")
fi
BIN=${BIN:-$P/build/worldvk-o3}
[ -x "$BIN" ] || { echo "error: $BIN not found; build it with tools/build-vk.sh -O3" >&2; exit 1; }
exec env "${envs[@]}" "$BIN" "${args[@]}"
