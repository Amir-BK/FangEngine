@echo off
rem Opens a rattlib game in its window, with reports: F8 stops it and takes a line about what is wrong, and a check that fails reports itself.
rem   tools\game.cmd rollervk          runs build\rollervk.exe (first: bash tools/wsl.sh TARGET=rollervk tools/build-vk-win.sh)
rem Every session is written down in FangReports in your home folder and goes at its end if nothing was reported. bash tools/report.sh list
rem Extra NAME=value pairs go to the game; quote each one: "FANG_REPORT=0" writes nothing down, "FANG_SOUND_VOLUME=0.5" is quieter.
setlocal
cd /d "%~dp0.."
if "%~1"=="" ( echo tools\game.cmd NAME ["FANG_NAME=value" ...]& exit /b 2 )
set "GAME=%~1"
if not exist "build\%GAME%.exe" ( echo build\%GAME%.exe not found: bash tools/wsl.sh TARGET=%GAME% tools/build-vk-win.sh& exit /b 1 )
set FANG_REPORT=1
:args
shift
if "%~1"=="" goto run
rem PowerShell drops the quotes, and cmd then splits NAME=value at the = sign: take the next word as the value
for /f "tokens=1* delims==" %%a in ("%~1") do if "%%b"=="" (set "%~1=%~2" & shift) else set "%~1"
goto args
:run
"build\%GAME%.exe" --window
