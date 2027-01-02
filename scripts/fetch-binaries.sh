#!/usr/bin/env bash
set -euo pipefail

tag="${1:?usage: scripts/fetch-binaries.sh <tag> <out-dir>}"
out="${2:?usage: scripts/fetch-binaries.sh <tag> <out-dir>}"
repo="${RASP_REPO:-pulkitxm/rasp}"
archives=(
  rasp-aarch64-apple-darwin.tar.xz
  rasp-x86_64-apple-darwin.tar.xz
  rasp-aarch64-unknown-linux-musl.tar.xz
  rasp-x86_64-unknown-linux-musl.tar.xz
  rasp-x86_64-pc-windows-msvc.zip
)
mkdir -p "$out/archives"
gh release download "$tag" --repo "$repo" --dir "$out/archives" --clobber \
  --pattern SHA256SUMS "${archives[@]/#/--pattern=}"
for archive in "${archives[@]}"; do
  if ! sum="$(grep -E "^[0-9a-f]{64} [ *]$archive\$" "$out/archives/SHA256SUMS")"; then
    echo "fetch-binaries: SHA256SUMS of $tag does not name $archive" >&2
    exit 1
  fi
  (cd "$out/archives" && sha256sum --check --strict --quiet <<<"$sum")
done
for archive in "${archives[@]/#/$out/archives/}"; do
  name="$(basename "$archive")"
  target="${name#rasp-}"
  target="${target%.tar.xz}"
  target="${target%.zip}"
  mkdir -p "$out/$target"
  case "$name" in
    *.zip) unzip -qo "$archive" -d "$out/$target" ;;
    *) tar -xJf "$archive" -C "$out/$target" ;;
  esac
done
