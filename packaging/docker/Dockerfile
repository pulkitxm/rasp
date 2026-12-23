FROM gcr.io/distroless/static-debian12
ARG TARGETARCH
COPY linux-${TARGETARCH}/rasp /usr/local/bin/rasp
COPY THIRD-PARTY-NOTICES.txt /usr/share/licenses/rasp/THIRD-PARTY-NOTICES.txt
WORKDIR /work
ENTRYPOINT ["/usr/local/bin/rasp"]
