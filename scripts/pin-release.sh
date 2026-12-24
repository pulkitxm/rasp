#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 1 ] || ! [[ "$1" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "usage: scripts/pin-release.sh vX.Y.Z" >&2
  exit 2
fi
tag="$1"

pin() {
  if [ "$(grep -cE "^$2$3\$" "$1")" -ne 1 ]; then
    echo "$1 does not have exactly one line like: $2$4" >&2
    exit 1
  fi
  sed -E "s|^($2)$3\$|\\1$4|" "$1" >"$1.pinned"
  cat "$1.pinned" >"$1"
  rm "$1.pinned"
}

number='[0-9]+\.[0-9]+\.[0-9]+'
pin .github/workflows/ci.yml ' +version: ' "v$number" "$tag"
pin .github/workflows/ci.yml " +test \"[$]INSTALLED\" = " "$number" "${tag#v}"
pin .github/workflows/rasp.yml ' +- uses: pulkitxm/rasp@' "v$number" "$tag"
