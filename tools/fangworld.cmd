@echo off
rem Interactive menu launcher and CLI dispatcher for FangWorld modes and Starlane on Windows.
rem Double-click from Explorer for the menu, or pass a mode name:
rem   tools\fangworld.cmd sandbox|drive|fly|survive|onslaught|bridge|starlane
setlocal
cd /d "%~dp0.."
set "CHOICE=%~1"
if not "%CHOICE%"=="" goto dispatch

:menu
cls
echo ========================================================
echo                   FangWorld Launcher
echo ========================================================
echo   [1] FangWorld Sandbox   (world, look, clouds, cars)
echo   [2] FangWorld Drive     (organic town, all vehicles)
echo   [3] FangWorld Flight    (An-2 biplane at airfield)
echo   [4] FangWorld Survival  (loot houses, survive nights)
echo   [5] FangWorld Onslaught (zombie horde mode)
echo   [6] Browser Bridge      (software world on localhost:8787)
echo   [7] Starlane            (3D rattlib game, Vulkan + sound)
echo   [Q] Quit
echo ========================================================
set /p "CHOICE=Select a mode [1-7, Q]: "

:dispatch
if /i "%CHOICE%"=="1" goto sandbox
if /i "%CHOICE%"=="sandbox" goto sandbox
if /i "%CHOICE%"=="2" goto drive
if /i "%CHOICE%"=="drive" goto drive
if /i "%CHOICE%"=="3" goto fly
if /i "%CHOICE%"=="fly" goto fly
if /i "%CHOICE%"=="4" goto survive
if /i "%CHOICE%"=="survive" goto survive
if /i "%CHOICE%"=="5" goto onslaught
if /i "%CHOICE%"=="onslaught" goto onslaught
if /i "%CHOICE%"=="6" goto bridge
if /i "%CHOICE%"=="bridge" goto bridge
if /i "%CHOICE%"=="7" goto starlane
if /i "%CHOICE%"=="starlane" goto starlane
if /i "%CHOICE%"=="q" exit /b 0
if /i "%CHOICE%"=="quit" exit /b 0
echo Unknown choice: %CHOICE%
exit /b 2

:sandbox
shift
call "%~dp0world.cmd" %*
exit /b %errorlevel%

:drive
shift
call "%~dp0drive.cmd" %*
exit /b %errorlevel%

:fly
shift
call "%~dp0fly.cmd" %*
exit /b %errorlevel%

:survive
shift
call "%~dp0survive.cmd" %*
exit /b %errorlevel%

:onslaught
shift
call "%~dp0onslaught.cmd" %*
exit /b %errorlevel%

:starlane
shift
call "%~dp0starlane.cmd" %*
exit /b %errorlevel%

:bridge
set "WINROOT=%cd%"
set "DRIVE=%WINROOT:~0,1%"
for %%d in (a b c d e f g h i j k l m n o p q r s t u v w x y z) do if /i "%DRIVE%"=="%%d" set "DRIVE=%%d"
set "WSLROOT=/mnt/%DRIVE%%WINROOT:~2%"
set "WSLROOT=%WSLROOT:\=/%"
echo Starting browser bridge on http://localhost:8787 (Ctrl+C to stop)...
cd /d "%~dp0..\bridge"
node server.mjs -- wsl -d rattle -u root -- "%WSLROOT%/build/world"
exit /b %errorlevel%
