@echo off
rem Opens the full FangWorld sandbox in a window on Windows, on the real GPU, with everything on:
rem the richer look, clouds, cars, walk-in houses, mountains, far terrain, distant trees/houses/roads, and bird flocks.
rem Runs build\worldvk.exe, which tools/build-vk-win.sh builds (in the WSL distro).
rem Click in the window to capture the mouse, Esc lets it go (Esc again ends the program).
rem Controls: WASD move, Shift walk / Space sprint, C free-fly, F board car or An-2, G airfield, O onslaught, T organic towns, F1 console.
rem Extra NAME=value pairs go to worldvk (fangvk/README.md lists them); quote each one, for instance:
rem   tools\world.cmd "FANG_VK_SIZE=1920x1080" "FANG_TIME=17:30"
rem F8 reports what is wrong (tools/survive.cmd says more); "FANG_REPORT=0" and "FANG_VK_SOUND=0" turn reports and sound off.
setlocal
cd /d "%~dp0.."
if not exist build\worldvk.exe (
  echo build\worldvk.exe not found: build it in the WSL distro with  bash tools/build-vk-win.sh
  exit /b 1
)
set FANG_VK_WINDOW=1
set FANG_REPORT=1
set FANG_VK_SOUND=1
set FANG_WEATHER=auto
set FANG_VK_LOOK=1
set FANG_VK_CLOUDS=1
set FANG_CARS=1
set FANG_HOUSES=1
set FANG_RELIEF=1
set FANG_VK_FAR=1
set FANG_VK_TREES=1
set FANG_VK_BIRDS=2048
:args
if "%~1"=="" goto run
rem PowerShell drops the quotes, and cmd then splits NAME=value at the = sign: take the next word as the value
for /f "tokens=1* delims==" %%a in ("%~1") do if "%%b"=="" (set "%~1=%~2" & shift) else set "%~1"
shift
goto args
:run
build\worldvk.exe
