#!/bin/bash
# The Linux half of tools/check-server.sh, which calls it; not for use by itself.
#   server-parts.sh OUT                     messages, digests, frames and saves by the proved netcheck, and messages by the stripped crate built by rustc and by Rattle
#   server-parts.sh OUT PORT WORD STEPS     the server, until it has done STEPS steps or is stopped. It keeps its world, for the next one with this OUT and PORT;
#                                           whom a zombie catches stays where they are (tools/check-horde.sh has those that are carried off)
#   server-parts.sh OUT mode                 whether the server refuses a mode that there is not
#   server-parts.sh OUT word                 whether it refuses a password that is longer than a client can send, and takes the longest that one can
#   server-parts.sh OUT load PORT FILE       FILE is the world of the next server on that PORT
#   server-parts.sh OUT stop PORT [forget]  stops that server, and waits for its end; forget: its world too
#   server-parts.sh OUT stamp PORT           the number of the island in the world that it keeps
#   server-parts.sh OUT kill PORT            kills it where it stands: it saves nothing more
[ "${1:-}" = "--help" ] && { sed -n '2,11p' "$0"; exit 0; }
set -euo pipefail
cd "$(dirname "$0")/.."
O=$1
if [ $# = 4 ] && [ "$2" = load ]; then
  rm -f "/tmp/fang-check-$3-world"* && cp "$4" "/tmp/fang-check-$3-world"
elif [ $# = 3 ] && [ "$2" = stamp ]; then
  build/worldserver --check "/tmp/fang-check-$3-world" | sed -n 's/.*: world \([0-9a-f]*\),.*/\1/p'
elif [ $# = 3 ] && [ "$2" = kill ]; then
  if [ -s "$O/server-$3.pid" ]; then
    p=$(cat "$O/server-$3.pid")
    kill -9 "$p" 2>/dev/null || true
    for _ in $(seq 100); do kill -0 "$p" 2>/dev/null || break; sleep 0.1; done
  fi
  rm -f "$O/server-$3.pid"
elif [ $# -ge 3 ] && [ "$2" = stop ]; then
  if [ -s "$O/server-$3.pid" ]; then
    p=$(cat "$O/server-$3.pid")
    kill "$p" 2>/dev/null || true
    for _ in $(seq 100); do kill -0 "$p" 2>/dev/null || break; sleep 0.1; done
  fi
  rm -f "$O/server-$3.pid"
  if [ "${4:-}" = forget ]; then rm -f "/tmp/fang-check-$3-world"*; fi
elif [ "${2:-}" = mode ]; then
  said=$(build/worldserver --listen 127.0.0.1:0 --mode x --steps 1 2>&1 || true)
  case "$said" in usage:*"--mode arcade|hardcore"*) echo "mode x: refused" ;; *) echo "mode x: $said" ;; esac
elif [ "${2:-}" = word ]; then
  w=$(printf 'w%.0s' $(seq 32))
  said=$(build/worldserver --listen 127.0.0.1:0 --word "${w}w" --steps 1 2>&1 || true)
  case "$said" in usage:*"at most 32 bytes"*) echo "33 bytes: refused" ;; *) echo "33 bytes: $said" ;; esac
  said=$(build/worldserver --listen 127.0.0.1:0 --word "$w" --steps 1 2>&1 || true)
  case "$said" in "worldserver: protocol"*) echo "32 bytes: taken" ;; *) echo "32 bytes: $said" ;; esac
elif [ $# = 4 ]; then
  build/worldserver --listen "0.0.0.0:$2" --word "$3" --steps "$4" --title Check --mode hardcore --caught stay --save "/tmp/fang-check-$2-world" --keeper "$(printf %s "only for the check" | sha256sum | cut -c1-64)" &
  echo $! > "$O/server-$2.pid"
  wait $! || true
else
  export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
  T=$(mktemp -d)
  trap 'rm -rf "$T"' EXIT
  rustc --edition 2021 -O -D warnings --crate-type rlib --crate-name wire_rs -o "$T/libwire_rs.rlib" world/wire_rs/src/lib.rs
  cp "$O/wires.rs" "$T/wires.rs"
  { sed -n '/^mod wires;/p; /^fn messages/,/^}/p' world/netcheck/src/main.rt; echo 'fn main() { messages(20000); }'; } > "$T/main.rs"
  rustc --edition 2021 -O -D warnings -C overflow-checks=on --extern wire="$T/libwire_rs.rlib" -o "$T/netcheck-rustc" "$T/main.rs"
  # and by Rattle's own Rust dialect, as our Linux client would be
  REPO=${RATTLE_REPO:-/root/rattle}
  L=$REPO/rattle/library
  RATTLE=${RATTLE:-$REPO/rattle/build/rattle}
  [ -x "$RATTLE" ] || RATTLE=$REPO/rattle/build/stage2/rattle
  cp -r world/wire_rs/src "$T/wire"
  "$RATTLE" build --unproved --crate-name netcheck --output "$T/netcheck-dialect" --library-crates core,os,access,heap,global,alloc,std \
    core=$L/core/src/lib.rt os=$L/os/src/lib.rt,core access=$L/access/src/lib.rt,core,os \
    heap=$L/heap/src/lib.rt,core,access,os global=$L/global/src/lib.rt,core \
    alloc=$L/alloc/src/lib.rt,core,global std=$L/std/src/lib.rt,core,access,alloc,global,heap,os \
    wire="$T/wire/lib.rs",core,std netcheck="$T/main.rs",core,std,wire
  "$T/netcheck-dialect" > "$O/messages-dialect.txt" &
  build/netcheck messages 20000 > "$O/messages-proved.txt" &
  "$T/netcheck-rustc" > "$O/messages-rustc.txt"
  wait
  build/netcheck digests > "$O/digests.txt"
  build/netcheck frames > "$O/frames.txt"
  build/netcheck saves 2000 "$T/save.bin" > "$O/saves.txt"
fi
