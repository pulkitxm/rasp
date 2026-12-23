#!/usr/bin/env bash
set -euo pipefail

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
install -m 755 "$1" "$work/rasp"
printf 'int  main( ){return 0;}\n' >"$work/a.c"
printf '<?php\necho   1;\n' >"$work/a.php"
printf 'echo   $1\n' >"$work/a.sh"
chmod 755 "$work"

expect() {
  local image=$1 code=$2 status=0 said wanted
  shift 2
  echo "== $image"
  said=$(timeout 600 docker run --rm -v "$work:/w:ro" -w /w -e RASP_TOOLS_DIR=/tmp/tools \
    -e RASP_CACHE_DIR=/tmp/cache -e RASP_LIBC -e HTTPS_PROXY ${DOCKER_ARGS:-} \
    "$image" /w/rasp fmt --check a.c a.php a.sh 2>&1) || status=$?
  echo "$said"
  if [ "$status" != "$code" ]; then
    echo "$image: exit $status, not $code" >&2
    exit 1
  fi
  for wanted in "$@"; do
    if ! grep -qF -- "$wanted" <<<"$said"; then
      echo "$image: the output does not say: $wanted" >&2
      exit 1
    fi
  done
}

for image in alpine:3.22 debian:trixie-slim fedora:43; do
  expect "$image" 1 'would reformat a.c' 'would reformat a.php' 'would reformat a.sh'
done
expect nixos/nix:latest 2 'programs.nix-ld' 'RASP_CLANG_FORMAT' 'would reformat a.sh'
RASP_LIBC=gnu expect alpine:3.22 2 'this system does not have /lib' 'RASP_CLANG_FORMAT'
