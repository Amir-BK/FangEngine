@echo off
rem Scans examples/*/src/main.rs for rattlib games and launches or checks them from one menu on Windows.
rem Double-click from Explorer for the menu, or pass flags/names: tools\rattlib.cmd [--list|--all|--browser|--check NAME|--dry-run NAME] [name]
setlocal
node "%~dp0rattlib-launcher.mjs" %*
exit /b %errorlevel%
