#!/bin/bash
# Checks fangnet, the engine's WebSocket client: tools/net-probe.rs is built four ways (rustc Linux, the Rattle compiler, rustc Windows,
# rustc wasm run by node with web/net.mjs), and each runs against tools/net-echo.mjs, a server written by hand in node: messages of 0 to
# 65536 bytes and a thousand small ones, fragments with a ping, the server's close and its vanishing, a dead port, 404, a wrong accept,
# the limits, a text, sockets dropped while opening and open, and that no call of the frame loop took over 20 ms. Under a minute.
#   bash tools/check-net.sh              build and check
#   bash tools/check-net.sh --no-build   check the programs already in build/net/
# Git Bash on Windows (node; the compilers are in the WSL distro `rattle`). The server runs on Windows, whose firewall lets nothing in
# from the distro, so the two Linux programs reach it through tools/net-relay.py, which it dials into. Not checked: wss, for there is no
# certificate here; the browser itself (node's WebSocket stands in); that a drop on Windows ends a line that is still opening (it ends by
# WinHTTP's own time limit, or here with the program).
[ "${1:-}" = "--help" ] && { sed -n '2,11p' "$0"; exit 0; }
set -uo pipefail
cd "$(dirname "$0")/.."
O=build/net
mkdir -p "$O"

if [ "${1:-}" = parts ]; then # the Linux half, called by this script
  export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-nightly-2026-08-15}
  case $2 in
    build)
      if [ "$3" = rattle ]; then
        REPO=${RATTLE_REPO:-/root/rattle}
        L=$REPO/rattle/library
        RATTLE=${RATTLE:-$REPO/rattle/build/rattle}
        [ -x "$RATTLE" ] || RATTLE=$REPO/rattle/build/stage2/rattle
        "$RATTLE" build --unproved --crate-name net_probe --output "$O/probe-rattle" --library-crates core,os,access,heap,global,alloc,std \
          core=$L/core/src/lib.rt os=$L/os/src/lib.rt,core access=$L/access/src/lib.rt,core,os \
          heap=$L/heap/src/lib.rt,core,access,os global=$L/global/src/lib.rt,core \
          alloc=$L/alloc/src/lib.rt,core,global std=$L/std/src/lib.rt,core,access,alloc,global,heap,os \
          fangnet="$PWD/fangnet/src/lib.rs",core,std net_probe="$PWD/tools/net-probe.rs",core,std,fangnet
      else
        T=$O/lib-$3
        mkdir -p "$T"
        F="--edition 2021 -O -D warnings"
        out="$O/probe-$3"
        link=""
        case $3 in # (every output with a stem of its own: rustc's scratch files are named after it)
          web) F="$F --target wasm32-wasip1"; out="$O/probe-web.wasm"; link="-C link-arg=--export=net_probe_step" ;;
          windows) F="$F --target x86_64-pc-windows-gnu -C target-feature=+crt-static"; out="$O/probe-windows.exe" ;;
        esac
        rustc $F -A dead_code --crate-type rlib --crate-name fangnet -o "$T/libfangnet.rlib" fangnet/src/lib.rs &&
          rustc $F $link --crate-name net_probe --extern fangnet="$T/libfangnet.rlib" -o "$out" tools/net-probe.rs
      fi ;;
    relay) exec python3 -B tools/net-relay.py ;;
    probe) NET_PROBE_URL=ws://127.0.0.1:$4 NET_PROBE_DEAD=ws://127.0.0.1:$5/ timeout 90 "$O/probe-$3" ;;
  esac
  exit $?
fi

[ "$(uname -s)" != Linux ] || { echo "check-net.sh: Git Bash on Windows (the programs for Linux are built and run in WSL)" >&2; exit 2; }
BUILDS="rustc rattle windows web"
lin() { bash tools/wsl.sh tools/check-net.sh "$@"; }
if [ "${1:-}" != --no-build ]; then
  pids=""
  for b in $BUILDS; do lin parts build $b > "$O/build-$b.txt" 2>&1 & pids="$pids $b:$!"; done
  for p in $pids; do wait "${p#*:}" || { echo "FAIL the build ${p%:*}"; tail -30 "$O/build-${p%:*}.txt"; failed=1; }; done
  [ -z "${failed:-}" ] || exit 1
  echo "PASS built four ways"
fi

# the first line of a file that a program in the background writes, once it has one that begins so
line() {
  for _ in $(seq 150); do grep -m1 "^$2 " "$1" 2> /dev/null && return; sleep 0.1; done
  return 1
}

# run BUILD: its own server, then the probe; the server's log is read afterwards
run() {
  local b=$1 server relay="" words status
  : > "$O/$b.txt"
  : > "$O/$b-server.txt"
  : > "$O/$b-relay.txt"
  case $b in
    rustc | rattle)
      lin parts relay > "$O/$b-relay.txt" 2>&1 &
      relay=$!
      words=($(line "$O/$b-relay.txt" FRONT)) || { echo "FAIL $b: no relay" > "$O/$b.txt"; return 1; }
      node tools/net-echo.mjs --tunnel "${words[3]}" > "$O/$b-server.txt" 2>&1 &
      server=$!
      lin parts probe $b "${words[1]}" "${words[5]}" > "$O/$b.txt" 2>&1
      status=$? ;;
    *)
      node tools/net-echo.mjs > "$O/$b-server.txt" 2>&1 &
      server=$!
      words=($(line "$O/$b-server.txt" PORT)) || { echo "FAIL $b: no server" > "$O/$b.txt"; kill $server; return 1; }
      (
        export NET_PROBE_URL=ws://127.0.0.1:${words[1]} NET_PROBE_DEAD=ws://127.0.0.1:${words[3]}/ MSYS2_ENV_CONV_EXCL=NET_PROBE_
        if [ $b = web ]; then timeout 90 node tools/net-wasm.mjs $O/probe-web.wasm; else timeout 90 $O/probe-windows.exe; fi
      ) > "$O/$b.txt" 2>&1
      status=$? ;;
  esac
  sleep 0.7 # for the last of the server's lines
  kill $server 2> /dev/null
  wait $server 2> /dev/null
  [ -z "$relay" ] || wait $relay 2> /dev/null
  return $status
}

verdict() { if [ "$1" = 0 ]; then echo "PASS $2"; else echo "FAIL $2"; status=1; fi; }
seen() { grep -c "^SEEN $1" "$log" 2> /dev/null; }

# one after another: side by side they hold each other up, and the probe measures how long its calls take
status=0
for b in $BUILDS; do
  run $b
  code=$?
  echo "---- $b"
  tr -d '\r' < "$O/$b.txt" | grep -v '^ALL PASS'
  log="$O/$b-server.txt"
  if [ $code != 0 ] || ! grep -q '^ALL PASS' "$O/$b.txt"; then echo "FAIL $b: the probe ended with $code"; status=1; fi
  ! grep -q BAD "$log"; verdict $? "the server saw no frame that breaks the rules, and every mask was another"
  [ "$(seen '/echo close 1000')" = 2 ] && [ "$(seen '/drop got bye')" = 1 ] && [ "$(seen '/drop close 1000')" = 1 ]
  verdict $? "a dropped socket that was open: what it sent last arrives, then a close"
  [ "$(seen '/close close ')" = 1 ] && [ "$(seen '/text close ')" = 1 ]; verdict $? "the server's close is answered, and a socket that gives up says so"
  came=$(($(seen '/slow came') + $(seen '/late came')))
  ended=$(($(seen '/slow ended') + $(seen '/late ended')))
  [ "$(seen '/slow came')" -ge 1 ] && [ $came = $ended ]; verdict $? "sockets dropped while opening: their lines end ($ended of $came)"
done
if [ $status = 0 ]; then echo "OK"; else echo "FAILED (see $O/)" >&2; fi
exit $status
