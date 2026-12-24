@echo off
rem Opens the flight demo in a window on Windows, with everything on (the mountain layer, the far terrain, the distant trees and houses),
rem on the real GPU, starting on foot beside the An-2 and the helicopter on their apron (F boards the nearer). Runs build\worldvk.exe, which tools/build-vk-win.sh
rem builds (in the WSL distro). Click in the window to capture the mouse, Esc lets it go (Esc again ends the program).
rem F1 opens a line for commands: tp town, tp airfield, towns, time 21:30, help.
rem Extra NAME=value pairs go to worldvk (fangvk/README.md lists them); quote each one, for instance
rem   tools\fly.cmd "FANG_VK_SIZE=1920x1080" "FANG_VK_TREES_KM=12"
rem With sound: "FANG_SOUND_VOLUME=0.4" makes it quieter, "FANG_VK_SOUND=0" turns it off. A value must not have a comma in it.
rem F8 reports what is wrong: the game stops, point with the mouse, type a line, Enter. For that every session is written down in FangReports in your
rem home folder and thrown away again at its end, unless there was a report or a crash; "FANG_REPORT=0" turns it off. To read them: bash tools/report.sh list
setlocal
cd /d "%~dp0.."
if not exist build\worldvk.exe (
  echo build\worldvk.exe not found: build it in the WSL distro with  bash tools/build-vk-win.sh
  exit /b 1
)
set FANG_VK_WINDOW=1
set FANG_REPORT=1
set FANG_VK_SOUND=1
set FANG_RELIEF=1
set FANG_VK_FAR=1
set FANG_VK_TREES=1
set FANG_VK_LOOK=1
set FANG_VK_START=1595953,-212432,280,272,3
set FANG_VK_AT_PLANE=1
:args
if "%~1"=="" goto run
rem PowerShell drops the quotes, and cmd then splits NAME=value at the = sign: take the next word as the value
for /f "tokens=1* delims==" %%a in ("%~1") do if "%%b"=="" (set "%~1=%~2" & shift) else set "%~1"
shift
goto args
:run
build\worldvk.exe
