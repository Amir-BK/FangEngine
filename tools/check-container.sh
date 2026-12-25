#!/bin/bash
# Checks the multiplayer server as it is to run on a machine of its own: in an empty container (world/worldserver/Dockerfile) with 256 MB and one core.
# One is played against by the clients of tools/check-server.sh, another by 32 players who walk about for a minute, and what that took is told.
# Uploads nothing; the containers and the image are gone afterwards.
#   bash tools/check-container.sh     70 s; Git Bash or Linux, with Docker running and node; after tools/build-server.sh
[ "${1:-}" = "--help" ] && { sed -n '2,5p' "$0"; exit 0; }
set -uo pipefail
cd "$(dirname "$0")/.."
[ -s build/worldserver ] || { echo "error: no build/worldserver: run tools/build-server.sh first" >&2; exit 1; }
docker version > /dev/null 2>&1 || { echo "error: Docker is not running" >&2; exit 1; }
O=build/container
mkdir -p "$O"
N=$((20000 + RANDOM % 20000))
IMAGE=fang-worldserver-check-$N
trap 'docker rm -f $IMAGE-clients $IMAGE-walkers > /dev/null 2>&1; docker volume rm $IMAGE-clients $IMAGE-walkers > /dev/null 2>&1; docker image rm $IMAGE > /dev/null 2>&1' EXIT
docker build -q -f world/worldserver/Dockerfile -t $IMAGE build > "$O/build.txt" 2>&1 || { cat "$O/build.txt" >&2; exit 1; }
echo "     image: $(docker image inspect -f '{{.Size}}' $IMAGE) bytes"
KEEPER=$(printf %s "only for the check" | sha256sum | cut -c1-64)
# play NAME PORT SECONDS: a container, and world/worldserver/NAME.mjs against it
play() {
  local c=$IMAGE-$1 script=$1
  [ "$1" = clients ] && script=check
  MSYS_NO_PATHCONV=1 docker run -d --name $c --restart unless-stopped --memory 256m --cpus 1 --read-only --cap-drop ALL --security-opt no-new-privileges \
    -v $c:/world -p 127.0.0.1:$2:3020 $IMAGE --save /world/world --word sesame --title Check --mode hardcore --caught stay --keeper "$KEEPER" > /dev/null || return 1
  for _ in $(seq 100); do docker logs $c > "$O/$1-server.txt" 2>&1; grep -q '^worldserver:' "$O/$1-server.txt" && break; sleep 0.2; done
  node world/worldserver/$script.mjs $2 sesame $3 "$(sed -n 's/^worldserver:.* world \([0-9a-f]*\) .*/\1/p' "$O/$1-server.txt")" > "$O/$1.txt" 2>&1
  local rc=$?
  [ "$(docker inspect -f '{{.State.Running}} {{.RestartCount}}' $c)" = "true 0" ] || { echo "FAIL it ended" >> "$O/$1.txt"; rc=1; }
  docker stats --no-stream --format 'memory at the end: {{.MemUsage}}' $c > "$O/$1-memory.txt"
  # stopped and started: the same world, which the volume has kept
  docker stop -t 20 $c > /dev/null && docker start $c > /dev/null
  for _ in $(seq 100); do docker logs $c > "$O/$1-server.txt" 2>&1; [ "$(grep -c 'players, .* houses from\|a new world' "$O/$1-server.txt")" = 2 ] && break; sleep 0.2; done
  local saved=$(sed -n 's/^worldserver: the world is saved, //p' "$O/$1-server.txt")
  [ -n "$saved" ] && grep -q "^worldserver: $saved from /world/world" "$O/$1-server.txt" || { echo "FAIL stopped with '$saved', and then: $(tail -1 "$O/$1-server.txt")" >> "$O/$1.txt"; rc=1; }
  echo "     stopped and started again with $saved" >> "$O/$1.txt"
  return $rc
}
play clients $N 5 & a=$!
play walkers $((N + 1)) 62 & b=$!
status=0
wait $a || status=1
wait $b || status=1
grep '^FAIL' "$O/clients.txt"
echo "PASS $(grep -c '^PASS' "$O/clients.txt") checks with clients"
cat "$O/walkers.txt" "$O/walkers-memory.txt" "$O/walkers-server.txt" | sed '/^PASS\|^FAIL\|^ /!s/^/     /'
if [ $status = 0 ]; then echo "OK"; else echo "FAILED (see $O/)" >&2; fi
exit $status
