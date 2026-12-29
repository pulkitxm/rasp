#!/usr/bin/env bash
set -euo pipefail

folder=${1:?usage: kotlin-sources.sh FOLDER}
list="$(cd "$(dirname "$0")/.." && pwd)/crates/rasp-kotlin/tests/sources.txt"
mirrors=(
  https://repo1.maven.org/maven2
  https://maven-central.storage-download.googleapis.com/maven2
)
attempts=6

download() {
  local file=$1 path=${2#"${mirrors[0]}/"} attempt
  for ((attempt = 0; attempt < attempts; attempt++)); do
    if ((attempt > 1)); then sleep $((5 * 2 ** (attempt - 2))); fi
    if curl -fsSL --max-time 120 -o "$file" "${mirrors[attempt % ${#mirrors[@]}]}/$path"; then
      return
    fi
  done
  return 1
}

mkdir -p "$folder"
cd "$folder"
while read -r sum url; do
  name=$(basename "$url" -sources.jar)
  download "$name.jar" "$url"
  echo "$sum  $name.jar" | shasum -a 256 -c - >/dev/null
  mkdir -p "$name"
  unzip -qo "$name.jar" '*.kt' -d "$name"
  rm "$name.jar"
done <"$list"
echo "$(find . -name '*.kt' | wc -l) Kotlin files of $(wc -l <"$list") public artifacts"
