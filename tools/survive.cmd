@echo off
rem Opens the survival game in a window on Windows, on the real GPU, with everything on: the look, clouds, cars, houses, the far view.
rem Runs build\worldvk.exe, which tools/build-vk-win.sh builds (in the WSL distro).
rem Click in the window to capture the mouse, Esc lets it go (Esc again ends the program).
rem WASD and mouse; left button hits or fires, right button aims, R reloads, E takes, searches and works doors, I is the bag, M the map, 1 to 9 what you
rem hold, eat or drink, C sneaks, Z lies down, Shift runs, and holds the breath while aiming, Page Up and Page Down set a gun's sights, F gets in and out of a
rem car or a boat. Night falls at 20:00. F1 opens a line for commands (help lists them).
rem This is Survival Arcade; "FANG_HARDCORE=1" is Hardcore Survival: nobody is sent after you, no supply crates, slower zombies (docs/design/modes.md).
rem Extra NAME=value pairs go to worldvk; quote each one, for instance   tools\survive.cmd "FANG_VK_SIZE=1920x1080" "FANG_TIME=19"
rem The world has its own weather; "FANG_WEATHER=storm" (clear, mist, windy, rain, snow, blizzard) holds one, "FANG_REDUCE_FLASHES=1" softens lightning.
rem Island mode is on by default (10 km radius): "FANG_ISLAND_KM=6" resizes it, "FANG_ISLAND=0" returns to the endless continent.
rem The island has rolling land, lakes, rivers and bridges, and one network of roads that joins its towns, airfields and sites; "FANG_ROADS=0" is the
rem straight country roads there were before, "FANG_RIVERS=0" the flatter land before that.
rem The sea and the lakes are deep and clear, to swim and to go by boat in; "FANG_SEA=0" is the shallow, opaque water there was before.
rem With sound: "FANG_SOUND_VOLUME=0.4" makes it quieter, "FANG_VK_SOUND=0" turns it off. A value must not have a comma in it.
rem "FANG_TAPE=build\my.tape" writes the session down, so that it can be played again exactly: bash tools/tape.sh (docs/design/feedback.md)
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
set FANG_SURVIVAL=1
set FANG_WEATHER=auto
:args
if "%~1"=="" goto run
rem PowerShell drops the quotes, and cmd then splits NAME=value at the = sign: take the next word as the value
for /f "tokens=1* delims==" %%a in ("%~1") do if "%%b"=="" (set "%~1=%~2" & shift) else set "%~1"
shift
goto args
:run
build\worldvk.exe
