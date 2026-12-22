@echo off
rem Plays the browser build: serves build\web to this machine and opens it in the default browser (needs WebGPU). Close this window to stop.
rem First, in the WSL distro: bash tools/build-web.sh (from Git Bash: bash tools/wsl.sh tools/build-web.sh)
cd /d "%~dp0.."
if not exist build\web\worldvk.wasm echo build\web is not built yet: bash tools/wsl.sh tools/build-web.sh & exit /b 1
start "" http://localhost:8790
node tools\serve-web.mjs
