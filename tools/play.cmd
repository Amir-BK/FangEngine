@echo off
rem Opens the FangEngine launcher and settings menu on Windows (resolution, fullscreen, VSync, volume, graphics, game mode).
rem Runs build\worldvk.exe, which tools/build-vk-win.sh builds (in the WSL distro).
rem Extra NAME=value pairs go to worldvk; quote each one, for instance   tools\play.cmd "FANG_SETTINGS=my-settings.txt"
rem F8 reports what is wrong (tools/survive.cmd says more); "FANG_REPORT=0" turns that and the recording of sessions off.
setlocal
cd /d "%~dp0.."
if not exist build\worldvk.exe (
  echo build\worldvk.exe not found: build it in the WSL distro with  bash tools/wsl.sh tools/build-vk-win.sh
  exit /b 1
)
set FANG_REPORT=1
rem Survival's island with rolling land, lakes and rivers, and its own network of roads; "FANG_ROADS=0", "FANG_RIVERS=0": without (the other modes
rem do not have them)
set FANG_RIVERS=1
set FANG_ROADS=1
rem Its sea and lakes are deep and clear, to swim in and to go by boat on; "FANG_SEA=0": without
set FANG_SEA=1
:args
if "%~1"=="" goto run
rem PowerShell drops the quotes, and cmd then splits NAME=value at the = sign: take the next word as the value
for /f "tokens=1* delims==" %%a in ("%~1") do if "%%b"=="" (set "%~1=%~2" & shift) else set "%~1"
shift
goto args
:run
build\worldvk.exe --launcher
