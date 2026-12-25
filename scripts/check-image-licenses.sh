#!/usr/bin/env bash
set -euo pipefail

image="${1:?usage: scripts/check-image-licenses.sh <image>}"
root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
container=""
cleanup() {
  if [ -n "$container" ]; then
    docker rm "$container" >/dev/null
  fi
  rm -rf "$work"
}
trap cleanup EXIT

container="$(docker create "$image")"
docker cp "$container:/usr/share/licenses/rasp" "$work/rasp"
python3 "$root/scripts/check-package-licenses.py" "$work/rasp"
