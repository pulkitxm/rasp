#!/usr/bin/env bash
set -euo pipefail

binaries="${1:?usage: scripts/stage-image.sh <binaries-dir> <context-dir>}"
context="${2:?usage: scripts/stage-image.sh <binaries-dir> <context-dir>}"
root="$(cd "$(dirname "$0")/.." && pwd)"
for pair in x86_64:amd64 aarch64:arm64; do
  install -D -m 755 "$binaries/${pair%%:*}-unknown-linux-musl/rasp" "$context/linux-${pair#*:}/rasp"
done
install -m 644 "$root/packaging/docker/Dockerfile" "$root/LICENSE" "$root/THIRD-PARTY-NOTICES.txt" "$context/"
