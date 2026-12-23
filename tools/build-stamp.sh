#!/bin/bash
# Prints in one line what a build is made of: the commit of this checkout, and whether the sources differ from it. The build scripts keep
# it beside the program (build/worldvk.build), and a tape (FANG_TAPE) says it.
# Usage: bash tools/build-stamp.sh     prints: commit=0123456789ab changed=no   (changed=HASH: of the changes to the .rs files; unknown: no git here)
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
# inside WSL the .git file of a worktree names a Windows path: read through it
g=(git)
if [ -f .git ]; then
  d=$(sed 's/^gitdir: //' .git | tr -d '\r')
  case "$d" in [A-Za-z]:*) command -v wslpath > /dev/null && g=(git --git-dir="$(wslpath "$d")" --work-tree=.) ;; esac
fi
g+=(-c safe.directory='*' -c core.fileMode=false -c core.autocrlf=true)
c=$("${g[@]}" rev-parse --short=12 HEAD 2> /dev/null) || { echo "commit=unknown changed=unknown"; exit 0; }
changes=$( { "${g[@]}" diff HEAD -- '*.rs'; "${g[@]}" ls-files --others --exclude-standard -- '*.rs' | sort | xargs -r cat; } 2> /dev/null)
if [ -z "$changes" ]; then echo "commit=$c changed=no"; else echo "commit=$c changed=$(echo "$changes" | tr -d '\r' | sha1sum | cut -c1-12)"; fi
