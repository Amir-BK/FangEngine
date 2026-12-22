#!/bin/bash
# Scans examples/*/src/main.rs for rattlib games and launches or checks them from one menu on Linux/WSL.
# Usage: bash tools/rattlib.sh [--list|--all|--browser|--check NAME|--dry-run NAME] [name]
exec node "$(dirname "$0")/rattlib-launcher.mjs" "$@"
