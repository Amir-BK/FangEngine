# The multiplayer server in a container that holds nothing but the proved program. After tools/build-server.sh, in the checkout:
#   docker build -f world/worldserver/Dockerfile -t fang-worldserver build
#   docker run -d --restart unless-stopped --memory 256m --read-only --cap-drop ALL -p 127.0.0.1:3020:3020 fang-worldserver --word WORD
# tools/check-container.sh does both and plays against it. Only a proxy on the same machine may reach the port (README.md, "Limits").
FROM scratch
COPY --chmod=755 worldserver /worldserver
USER 65534:65534
EXPOSE 3020
# (it saves nothing yet, and a container's first process does not end by a signal that it has not asked for)
STOPSIGNAL SIGKILL
ENTRYPOINT ["/worldserver", "--listen", "0.0.0.0:3020"]
