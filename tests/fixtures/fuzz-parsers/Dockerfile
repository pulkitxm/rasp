# syntax=docker/dockerfile:1
ARG BASE=alpine:3
FROM ${BASE} AS build
WORKDIR "/a b"
COPY --from=0 --chown=a:b ["x", "y/"]
RUN <<EOF
echo a \
  # note
  b
EOF
RUN apk add \
  # why
  curl && \
  true
ENV A=1 B="two \" three"
HEALTHCHECK CMD ["a", "b"]
