@echo off
rem Opens FangWorld directly in Onslaught zombie horde mode on Windows, on the real GPU.
rem Runs build\worldvk.exe, which tools/build-vk-win.sh builds (in the WSL distro).
rem Controls: WASD move, Mouse look, Shift walk / Space sprint, O toggle onslaught, F1 console (car TYPE spawns a vehicle).
rem Click in the window to capture the mouse, Esc lets it go (Esc again ends the program).
rem Extra NAME=value pairs go to worldvk; quote each one, for instance:
rem   tools\onslaught.cmd "FANG_HORDE=1000" "FANG_TIME=22:00"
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
set FANG_CMD=onslaught
:args
if "%~1"=="" goto run
rem PowerShell drops the quotes, and cmd then splits NAME=value at the = sign: take the next word as the value
for /f "tokens=1* delims==" %%a in ("%~1") do if "%%b"=="" (set "%~1=%~2" & shift) else set "%~1"
shift
goto args
:run
build\worldvk.exe
