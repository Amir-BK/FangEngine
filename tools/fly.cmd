@echo off
rem Opens the flight demo in a window on Windows, with everything on (the mountain layer, the far terrain, the distant trees and houses),
rem on the real GPU, starting on foot beside the An-2 on its apron (F boards it). Runs build\worldvk.exe, which tools/build-vk-win.sh
rem builds (in the WSL distro). Click in the window to capture the mouse, Esc lets it go (Esc again ends the program).
rem Extra NAME=value pairs go to worldvk (fangvk/README.md lists them); quote each one, for instance
rem   tools\fly.cmd "FANG_VK_SIZE=1920x1080" "FANG_VK_TREES_KM=12"
setlocal
cd /d "%~dp0.."
if not exist build\worldvk.exe (
  echo build\worldvk.exe not found: build it in the WSL distro with  bash tools/build-vk-win.sh
  exit /b 1
)
set FANG_VK_WINDOW=1
set FANG_RELIEF=1
set FANG_VK_FAR=1
set FANG_VK_TREES=1
set FANG_VK_START=1595953,-212432,280,272,3
set FANG_VK_AT_PLANE=1
:args
if "%~1"=="" goto run
set "%~1"
shift
goto args
:run
build\worldvk.exe
