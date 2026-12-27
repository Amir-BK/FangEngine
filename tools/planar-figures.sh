#!/bin/bash
# The planar figures (a man, a woman, their hair and beards, one zombie): makes world/worldlib/src/planardata.rs from tools/planar/*.py. From Git Bash.
#   --picture   also draws them, arms down, to build/shape/man.png, man-stubble.png, woman.png and zombie.png
# Needs Python with numpy (and Pillow for the pictures). Shapes are in centimetres above the feet, in the skeleton's rest pose.
set -e
cd "$(dirname "$0")/planar"
case "$1" in --help|-h) sed -n 2,4p ../planar-figures.sh; exit 0;; esac
PYTHONDONTWRITEBYTECODE=1 python body.py "$@"
