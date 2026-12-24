#!/bin/bash
# A multiplayer server on this machine, until Ctrl-C: the launcher finds it by itself and has a row "This machine" for it. Only this machine reaches it.
# Usage (Linux; from Windows tools\server.cmd): bash tools/server-here.sh [--mode hardcore] [--word WORD] [--title NAME] [--listen 127.0.0.1:PORT]
#   Without --mode it is Survival Arcade; so far the list and the console say which it is, and nothing in play differs (docs/design/modes.md).
#   Without --word nobody is asked for a password. It says the secret that opens its console (world/worldserver/console.html), and keeps its world
#   in work/server-here/world: the next time everything is as it was left. After tools/build-server.sh.
[ "${1:-}" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
set -euo pipefail
cd "$(dirname "$0")/.."
[ -s build/worldserver ] || { echo "error: no build/worldserver: run  bash tools/wsl.sh tools/build-server.sh  first" >&2; exit 1; }
D=work/server-here
mkdir -p "$D"
[ -s "$D/secret" ] || (umask 077; head -c 200 /dev/urandom | LC_ALL=C tr -dc a-z | cut -c1-12 > "$D/secret")
S=$(cat "$D/secret")
echo "The launcher finds this server by itself: mode Online, Choose a server. Ctrl-C ends it."
echo "Its console: open world/worldserver/console.html in a browser, address ws://127.0.0.1:3020/, secret $S"
exec build/worldserver --listen 127.0.0.1:3020 --title "This machine" --save "$D/world" --keeper "$(printf %s "$S" | sha256sum | cut -c1-64)" "$@"
