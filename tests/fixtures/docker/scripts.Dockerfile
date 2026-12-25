# escape=\
FROM debian:12
RUN cd /tmp && ls $HOME/* && echo "a" > b
RUN sudo rm -rf /x
RUN ssh host; top; service nginx start; shutdown now
RUN set -eux; \
    # a comment inside
    for f in $(ls *.txt); do cat $f; done; \
    if [ $A == "b" ]; then echo `date`; fi

RUN echo one
RUN echo two
# hadolint ignore=DL3003,SC2086
RUN cd $dir
# hadolint shell=bash
RUN [[ -f a ]] && source ./env
RUN <<EOF
cd /tmp
echo $name
EOF
RUN <<'EOF' bash
echo "$undefined" | cat
EOF
RUN ["echo", "exec form"]
RUN --mount=type=cache,target=/var/cache/apt --mount=type=cache,target=/var/lib/apt apt-get update && apt-get install -y curl=1
RUN useradd -u 123456789 app
RUN ln -sf /bin/bash /bin/sh
RUN export A=1; echo "${A}" '$B' "$(whoami)"
RUN case $x in a) echo 1;; *) echo 2;; esac
RUN function f() { local a=$1; echo $a; }; f "x"
RUN chmod 777 /app || true
USER app
CMD ["sh", "-c", "echo hi"]
