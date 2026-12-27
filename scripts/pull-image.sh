#!/usr/bin/env bash
set -euo pipefail
image="$1"
for pause in 0 5 20 60; do
  sleep "$pause"
  if timeout -k 10 300 docker pull --quiet "$image" >/dev/null; then
    exit 0
  fi
  echo "$image could not be fetched yet" >&2
done
exit 1
