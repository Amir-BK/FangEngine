#!/bin/bash
# The planar figures (a man, a woman, their hair, clothes, packs and hats, and the dead): makes world/worldlib/src/planardata.rs from tools/planar/*.py. From Git Bash.
#   --picture [NAME ...]  also draws them, arms down, to build/shape/NAME.png (the names: LOOKS in tools/planar/figures.py)
#   --dead [NAME ...]     draws the dead instead, from the shapes alone, to build/shape/dead-LOD.png (LOD=full, near or far; the names: FIGURES in tools/planar/dead.py)
# Needs Python with numpy (and Pillow for the pictures). Shapes are in centimetres above the feet, in the skeleton's rest pose.
set -e
cd "$(dirname "$0")/planar"
case "$1" in --help|-h) sed -n 2,5p ../planar-figures.sh; exit 0;; --dead) shift; PYTHONDONTWRITEBYTECODE=1 python look.py "$@"; exit;; esac
PYTHONDONTWRITEBYTECODE=1 python figures.py "$@"
