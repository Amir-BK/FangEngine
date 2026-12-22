@echo off
rem Starts survival beside a helicopter with a Mosin-Nagant, M1 Garand, Winchester and 40 rifle rounds.
rem Usage: tools\airlift.cmd    after building build\worldvk.exe with tools/build-vk-win.sh
rem 1/2/3 select a rifle, R loads it. F boards, Shift lifts, Ctrl descends, WASD moves, Q/E turn, V changes view.
setlocal
set "FANG_CMD=heli;give mosin;give garand;give winchester;give ammo308 40"
call "%~dp0survive.cmd"
