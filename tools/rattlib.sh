#!/bin/bash
# Launches the unified FangEngine menu: FangWorld & Survival variants plus live cross-worktree rattlib scanner.
# Usage: bash tools/rattlib.sh [--list|--all|--local-only|--browser|--check NAME|--dry-run NAME] [name]
exec node "$(dirname "$0")/rattlib-launcher.mjs" "$@"
