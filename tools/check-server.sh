#!/bin/bash
# Checks the multiplayer server and what it shares with the clients. Git Bash on Windows (it needs node), or Linux.
#   bash tools/check-server.sh [--no-build] [SECONDS]   SECONDS: how long random bytes go on, 20 if not given (from 60 on, also that a silent player is let go). A minute after the build
# 1. world/*_rs is what tools/strip.sh makes of the plain Rattle, 2. the proved build (tools/build-server.sh), 3. messages made up, written, read and
# spoilt give the same text from the proved crate and from the stripped one, built by rustc and by Rattle, 4. hashes and frames against Python's, 5. saves through a
# file and back, and spoilt ones refused, 6. clients against the running server (world/worldserver/check.mjs), 7. the inventory, on a server with a
# save of before the grid inventory: nothing is lost, a full pack goes from one to another, and all is there after a kill (bags.mjs). The server's port
# is a free one, and it ends by itself.
[ "${1:-}" = "--help" ] && { sed -n '2,8p' "$0"; exit 0; }
set -uo pipefail
cd "$(dirname "$0")/.."
BUILD=1
[ "${1:-}" = --no-build ] && { BUILD=0; shift; }
SECONDS_OF_NOISE=${1:-20}
O=build/server
mkdir -p "$O"
rm -f "$O"/*.txt
status=0
lin() { if [ "$(uname -s)" = Linux ]; then bash "$@"; else bash tools/wsl.sh "$@"; fi; }
PY=python3; python3 -c "" 2>/dev/null || PY=python
verdict() { if [ "$1" = 0 ]; then echo "PASS $2"; else echo "FAIL $2"; status=1; fi; }

bash tools/strip.sh --check || status=1
bash tools/strip.sh --file world/netcheck/src/wires.rt "$O/wires.rs" || exit 1
if [ $BUILD = 1 ]; then
  lin tools/build-server.sh > "$O/build.txt" 2>&1
  rc=$?
  grep '^PROVED' "$O/build.txt" | sed 's/, [0-9]* bytes//'
  verdict $rc "the proved build"
  [ $rc = 0 ] || { grep -E '^error|^FAIL|goal ' "$O/build.txt" | head -20; exit 1; }
fi
lin tools/server-parts.sh "$O" > "$O/parts.txt" 2>&1 || { cat "$O/parts.txt"; status=1; }
N=20000
cmp -s "$O/messages-proved.txt" "$O/messages-rustc.txt"; verdict $? "messages: the proved crate and the stripped one built by rustc give the same text"
cmp -s "$O/messages-proved.txt" "$O/messages-dialect.txt"; verdict $? "and the stripped one built by Rattle"
awk -v n=$N '$2 != "sum" && $2 < 2 && $3 != n { bad = 1 } END { exit !(NR == 16 && !bad) }' "$O/messages-proved.txt"; verdict $? "every message comes back as it was written ($((N * 8)) of them)"
"$PY" - "$O/digests.txt" <<'E2'
import base64, hashlib, sys
lines = open(sys.argv[1]).read().split('\n')
ok = 0
for n in range(300):
    text = bytes((n + i * 7) % 256 for i in range(n))
    want = '%d %s %s %s' % (n, hashlib.sha1(text).hexdigest(), hashlib.sha256(text).hexdigest(), base64.b64encode(text).decode())
    ok += lines[n].rstrip() == want.rstrip()
sys.exit(ok != 300)
E2
verdict $? "SHA-1, SHA-256 and base64 of 300 texts against Python's"
"$PY" - "$O/frames.txt" <<'E2'
import hashlib, struct, sys
want = []
for n in [0, 1, 125, 126, 127, 255, 256, 1320, 4096, 65000]:
    head = bytes([130, n]) if n < 126 else bytes([130, 126]) + struct.pack('>H', n)
    want.append('%d %s' % (n, hashlib.sha256(head + bytes((n + i * 7) % 256 for i in range(n))).hexdigest()))
sys.exit(open(sys.argv[1]).read().split('\n')[:-1] != want)
E2
verdict $? "WebSocket frames of 0 to 65000 bytes against Python's"
[ "$(cat "$O/saves.txt" 2>/dev/null)" = "saves 2000 back 2000 refused 6000" ]; verdict $? "2000 saves come back from a file as they were, and 6000 spoilt ones are refused"
lin tools/server-parts.sh "$O" mode > "$O/mode.txt" 2>&1; grep -q "^mode x: refused" "$O/mode.txt"; verdict $? "a mode that there is not: the server says how it is started, and ends"
lin tools/server-parts.sh "$O" word > "$O/word.txt" 2>&1; grep -q "^33 bytes: refused" "$O/word.txt" && grep -q "^32 bytes: taken" "$O/word.txt"; verdict $? "a password longer than a client can send is refused at the start, and one of 32 bytes is taken"
PORT=$((20000 + RANDOM % 20000))
lin tools/server-parts.sh "$O" $PORT sesame $(((SECONDS_OF_NOISE + 60) * 30)) > "$O/server.txt" 2>&1 &
server=$!
for _ in $(seq 100); do grep -q '^worldserver:' "$O/server.txt" && break; sleep 0.1; done
node world/worldserver/check.mjs $PORT sesame "$SECONDS_OF_NOISE" "$(sed -n 's/^worldserver:.* world \([0-9a-f]*\) .*/\1/p' "$O/server.txt")" | tee "$O/clients.txt"
grep -q '^ALL PASS' "$O/clients.txt" || status=1
kill -0 $server 2>/dev/null; verdict $? "the server still runs"
lin tools/server-parts.sh "$O" stop $PORT; wait $server 2>/dev/null
stamp=$(lin tools/server-parts.sh "$O" stamp $PORT)
lin tools/server-parts.sh "$O" stop $PORT forget
grep -q '^worldserver: the world is saved, .* ground, [1-9][0-9]* players' "$O/server.txt"; verdict $? "told to end, it saves its world"
grep '^step' "$O/server.txt" | sed 's/^/     /'

# the inventory: on a server that has a save of the format before it
PORT=$((20000 + RANDOM % 20000))
node world/worldserver/bags.mjs save tools/fixtures/save3-full.bin "$O/bags.bin" "${stamp:?}" || status=1
lin tools/server-parts.sh "$O" load $PORT "$O/bags.bin"
world=
: > "$O/bags.txt"
for part in first again; do
  lin tools/server-parts.sh "$O" $PORT sesame 9000 > "$O/bags-server-$part.txt" 2>&1 &
  server=$!
  for _ in $(seq 100); do grep -q ' from /tmp/' "$O/bags-server-$part.txt" && break; sleep 0.1; done
  world=$(sed -n 's/^worldserver:.* world \([0-9a-f]*\) .*/\1/p' "$O/bags-server-$part.txt")
  node world/worldserver/bags.mjs $part $PORT "$world" "$O/bags.json" | tee -a "$O/bags.txt"
  [ "${PIPESTATUS[0]}" = 0 ] || status=1
  if [ $part = first ]; then
    lin tools/server-parts.sh "$O" kill $PORT
  else
    lin tools/server-parts.sh "$O" stop $PORT forget
  fi
  wait $server 2>/dev/null
done
[ "$(grep -c '^ALL PASS' "$O/bags.txt")" = 2 ] || status=1
if [ $status = 0 ]; then echo "OK"; else echo "FAILED (see $O/)" >&2; fi
exit $status
