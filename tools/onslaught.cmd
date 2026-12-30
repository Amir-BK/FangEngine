@echo off
rem Opens FangWorld in Onslaught on Windows, on the real GPU: a gun, cards at every level, and a horde that breaks houses (world/GUIDE.md).
rem Runs build\worldvk.exe, which tools/build-vk-win.sh builds (in the WSL distro).
rem Controls: WASD move, mouse look, Shift sprint, Space jump, left button fire where you look, 1 to 3 take a card, R other cards, Enter again.
rem Click in the window to capture the mouse, Esc lets it go (Esc again ends the program).
rem Extra NAME=value pairs go to worldvk; quote each one, for instance:
rem   tools\onslaught.cmd "FANG_TIME=22:00"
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
set FANG_CMD=onslaught
:args
if "%~1"=="" goto run
rem PowerShell drops the quotes, and cmd then splits NAME=value at the = sign: take the next word as the value
for /f "tokens=1* delims==" %%a in ("%~1") do if "%%b"=="" (set "%~1=%~2" & shift) else set "%~1"
shift
goto args
:run
build\worldvk.exe
