# docker build -f probes/server/Dockerfile build   (after prove.sh; the folder with the binary is what is sent)
FROM scratch
COPY spike-server /server
EXPOSE 3020
CMD ["/server"]
