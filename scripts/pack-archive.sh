#!/usr/bin/env bash
set -euo pipefail

usage="usage: scripts/pack-archive.sh <target> <binary> <out-dir>"
target="${1:?$usage}"
binary="${2:?$usage}"
out="${3:?$usage}"
root="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

files=(LICENSE THIRD-PARTY-LICENSES.txt)
cp "${files[@]/#/$root/}" "$stage"
if [[ "$target" == *windows* ]]; then
  cp "$binary" "$stage/rasp.exe"
  archive="$out/rasp-$target.zip"
  (cd "$stage" && 7z a -tzip -mx=9 "$(command -v cygpath >/dev/null && cygpath -w "$archive" || echo "$archive")" rasp.exe "${files[@]}" >/dev/null)
else
  install -m 755 "$binary" "$stage/rasp"
  archive="$out/rasp-$target.tar.xz"
  tar -C "$stage" -cf - rasp "${files[@]}" | xz -9e -T0 >"$archive"
fi
echo "$target: binary $(wc -c <"$binary") bytes, archive $(wc -c <"$archive") bytes"
