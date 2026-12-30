@echo off
rem Starts Squad: four against a walled base, in turns, to bring a captive out (world/GUIDE.md).
rem Usage: tools\squad.cmd    after building build\worldvk.exe with tools/build-vk-win.sh
rem Click goes and shoots, right click aims, 1 to 5 and Space choose, C crouches, F burst, R loads, G grenade, B bandage, Enter ends the turn.
setlocal
set "FANG_CMD=squad"
call "%~dp0survive.cmd" %*
