# The multiplayer server in a container that holds nothing but the proved program. After tools/build-server.sh, in the checkout:
#   docker build -f world/worldserver/Dockerfile -t fang-worldserver build
#   docker run -d --restart unless-stopped --memory 256m --read-only --cap-drop ALL -v fang-world:/world -p 127.0.0.1:3020:3020 fang-worldserver --save /world/world --word WORD
# tools/check-container.sh does both and plays against it. Only a proxy on the same machine may reach the port (README.md, "Limits").
FROM scratch
COPY --chmod=755 worldserver /worldserver
USER 65534:65534
# (a folder of that user; a new volume that is put there becomes one, too)
WORKDIR /world
EXPOSE 3020
# (it tells the players, saves the world and ends, which takes a second or two: docker waits ten)
STOPSIGNAL SIGTERM
ENTRYPOINT ["/worldserver", "--listen", "0.0.0.0:3020"]
