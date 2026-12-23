#!/usr/bin/env bash
set -euo pipefail

folder=${1:?usage: kotlin-sources.sh FOLDER}
list="$(cd "$(dirname "$0")/.." && pwd)/crates/rasp-kotlin/tests/sources.txt"
mkdir -p "$folder"
cd "$folder"
while read -r sum url; do
  name=$(basename "$url" -sources.jar)
  curl -fsSL --retry 8 --retry-max-time 600 --max-time 120 -o "$name.jar" "$url"
  echo "$sum  $name.jar" | shasum -a 256 -c - >/dev/null
  mkdir -p "$name"
  unzip -qo "$name.jar" '*.kt' -d "$name"
  rm "$name.jar"
done < "$list"
echo "$(find . -name '*.kt' | wc -l) Kotlin files of $(wc -l < "$list") public artifacts"
