@echo off
rem The warehouse in a window: textured models lit by rays (fangray). Needs a card with ray cores, build\warehouse.exe and the models (examples\warehouse\README.md).
rem Click, then W A S D and the mouse; Q and E down and up; Shift faster; 1-6 places to look from; T the time of day; V how many pixels are drawn; F the frames a second on or off;
rem F11 the whole screen; Esc lets the mouse go, Esc again ends. Stand still and the picture gets better for half a minute.
rem   tools\warehouse.cmd --small     textures of half the size, for a card with little memory free
setlocal
cd /d "%~dp0.."
if "%FANG_ASSETS%"=="" set FANG_ASSETS=D:\FangAssets
if not exist build\warehouse.exe (
  echo build\warehouse.exe not found: build it with  bash tools/wsl.sh tools/build-ray-win.sh
  exit /b 1
)
build\warehouse.exe %*
if errorlevel 1 pause
