@echo off
rem Opens Starlane (3D rattlib space trench shooter on Vulkan with sound) in a window on Windows.
rem Runs build\starlanevk.exe, which  bash tools/wsl.sh TARGET=starlanevk tools/build-vk-win.sh  builds (in the WSL distro).
rem Controls: Arrows/WASD steer and climb/dive, Space fires, Shift boosts, Enter restarts, Esc quits.
setlocal
cd /d "%~dp0.."
if not exist build\starlanevk.exe (
  echo build\starlanevk.exe not found: build it with  bash tools/wsl.sh TARGET=starlanevk tools/build-vk-win.sh
  exit /b 1
)
build\starlanevk.exe
