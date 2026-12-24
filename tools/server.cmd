@echo off
rem A multiplayer server on this machine, in this window, until Ctrl-C: the game's launcher finds it by itself (mode Online, Choose a server).
rem Runs build/worldserver in the WSL distro, which  bash tools/wsl.sh tools/build-server.sh  builds. tools/server-here.sh has the options, for
rem instance   tools\server.cmd --word sesame   for a password, --mode hardcore for Hardcore Survival.
setlocal
cd /d "%~dp0.."
wsl -d rattle -u root -- bash tools/server-here.sh %*
