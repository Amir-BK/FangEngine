#!/bin/bash
# Runs one of the programs beside it on Linux, for tools/report.sh: run.sh NAME FILE     FILE: its arguments, each ended by a zero byte
cd "$(dirname "$0")/../.." || exit 2
mapfile -d '' -t a < "$2"
exec python3 -B "tools/feedback/$1.py" "${a[@]}"
