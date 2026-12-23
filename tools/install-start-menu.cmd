@echo off
rem Registers or removes the FangEngine Launcher shortcut in the Windows Start Menu.
rem Usage: tools\install-start-menu.cmd [--uninstall]
setlocal
set "PSARGS="
if /i "%~1"=="--uninstall" set "PSARGS=-Uninstall"
if /i "%~1"=="-Uninstall" set "PSARGS=-Uninstall"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install-start-menu.ps1" %PSARGS%
exit /b %errorlevel%
