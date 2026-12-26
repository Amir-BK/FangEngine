@echo off
rem Starts the Test Map: a small island with every vehicle and item laid out at its airfield, and no zombies (docs/design/modes.md).
rem Usage: tools\testmap.cmd    after building build\worldvk.exe with tools/build-vk-win.sh; NAME=value pairs as for tools\survive.cmd
rem E takes, F drives and flies. F1 opens the console: tp boat, tp boat ferry, tp spawn (back to the start), zombies 6.
setlocal
set "FANG_TEST_MAP=1"
call "%~dp0survive.cmd" %*
