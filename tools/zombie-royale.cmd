@echo off
rem Starts Zombie Royale: Battle Royale with zombies all over the island, which come for shots and break into houses (docs/design/modes.md).
rem Usage: tools\zombie-royale.cmd    after building build\worldvk.exe with tools/build-vk-win.sh; NAME=value pairs as for tools\royale.cmd
setlocal
set "FANG_ROYALE_ZOMBIES=1"
call "%~dp0royale.cmd" %*
