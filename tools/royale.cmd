@echo off
rem Starts Battle Royale: the player and 19 bots jump over a small island with nothing, a circle closes, the last one alive wins (docs/design/modes.md).
rem Usage: tools\royale.cmd    after building build\worldvk.exe with tools/build-vk-win.sh; NAME=value pairs as for tools\survive.cmd
rem Enter after a round begins the next one on another island. "FANG_ROYALE_SEED=7" begins with the same round every time.
setlocal
set "FANG_ROYALE=1"
call "%~dp0survive.cmd" %*
