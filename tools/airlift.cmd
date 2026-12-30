@echo off
rem Starts Airlift: supplies between walled colonies by helicopter, on little fuel, over towns full of the dead (world/GUIDE.md).
rem Usage: tools\airlift.cmd    after building build\worldvk.exe with tools/build-vk-win.sh
rem 1 to 3 take a job. Shift lifts, Ctrl descends, WASD moves, Q/E turn, B hovers. R lets the line out and in, Space lets go, T drops a siren, M is the map.
setlocal
set "FANG_CMD=airlift"
call "%~dp0survive.cmd" %*
