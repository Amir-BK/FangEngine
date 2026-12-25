#!/bin/bash
# Which build of the game draws the pictures of a scripted check on the real GPU: sourced by the checks that play worldvk without a window.
#   . tools/drawn.sh        then:  node bridge/snapshot.mjs ... -- "${DRAWN[@]}" [NAME=value ...] "$DRAWN_GAME"
#   DRAW=wsl   build/worldvk-rustc in the distro, through Mesa's Vulkan on Direct3D (/opt/mesa-dzn): the default where the distro has that driver
#   DRAW=exe   build/worldvk.exe (tools/build-vk-win.sh) on Windows, through the graphics card's own driver: the default where it has not.
#              There the distro has only Mesa's drawing on the processor, many times slower. No window opens: the game still talks to snapshot.mjs.
if [ -z "${DRAW:-}" ]; then
  if MSYS_NO_PATHCONV=1 wsl -d rattle -u root -- test -f /opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json < /dev/null; then DRAW=wsl; else DRAW=exe; fi
fi
case "$DRAW" in
  wsl)
    DRAWN_GAME=$(pwd -W 2>/dev/null || pwd)
    case "$DRAWN_GAME" in [A-Za-z]:*) DRAWN_GAME="/mnt/$(echo "${DRAWN_GAME:0:1}" | tr 'A-Z' 'a-z')${DRAWN_GAME:2}" ;; esac
    DRAWN_GAME=$DRAWN_GAME/build/worldvk-rustc
    DRAWN=(wsl -d rattle -u root -- env VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json LD_LIBRARY_PATH=/usr/lib/wsl/lib) ;;
  exe)
    DRAWN_GAME=./build/worldvk.exe
    [ -f "$DRAWN_GAME" ] || { echo "no build/worldvk.exe (bash tools/wsl.sh tools/build-vk-win.sh)" >&2; exit 2; }
    DRAWN=(env FANG_SETTINGS=none) ;;   # (not the player's own settings)
  *) echo "DRAW is wsl or exe, not $DRAW" >&2; exit 2 ;;
esac
