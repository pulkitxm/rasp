FROM gcr.io/distroless/static-debian12
ARG TARGETARCH
COPY linux-${TARGETARCH}/rasp /usr/local/bin/rasp
COPY LICENSE THIRD-PARTY-LICENSES.txt /usr/share/licenses/rasp/
WORKDIR /work
ENTRYPOINT ["/usr/local/bin/rasp"]
