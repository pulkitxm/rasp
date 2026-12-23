#!/usr/bin/env bash
set -euo pipefail

rasp=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
project=$(mktemp -d)
trap 'rm -rf "$project"' EXIT
cd "$project"

mkdir -p .git .github/workflows
echo 'echo hi' > run.sh
echo 'FROM scratch' > Dockerfile
echo 'let one = 1' > one.swift
echo 'val one = 1' > one.kt
echo 'locals {}' > main.tf
echo 'int one;' > one.c
echo 'class One {}' > One.java
echo 'syntax = "proto3";' > one.proto
echo '<?php' > one.php
echo '# One' > one.md
echo 'on: push' > .github/workflows/one.yml

mkdir -p java/.git
echo 'class One {}' > java/One.java
printf '[fmt.java]\nruntime = "jvm"\n\n[lint.java]\nengine = "pmd"\n' > java/rasp.toml

install_all() {
  "$rasp" init &&
    (cd java && "$rasp" fmt --no-cache . && "$rasp" lint --no-cache .)
}

for pause in 0 5 15 45 90; do
  sleep "$pause"
  if install_all; then
    exit 0
  fi
  echo "a tool could not be installed" >&2
done
exit 1
