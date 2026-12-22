@echo off
rem Launches the unified FangEngine menu: FangWorld & Survival variants plus live cross-worktree rattlib scanner.
rem Double-click from Explorer or run from Start Menu; flags: [--list|--all|--local-only|--browser|--check NAME|--dry-run NAME] [name]
setlocal
node "%~dp0rattlib-launcher.mjs" %*
exit /b %errorlevel%
