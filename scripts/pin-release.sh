#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 2 ] || ! [[ $1 =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "usage: scripts/pin-release.sh <tag such as v0.2.0> <checkout>" >&2
  exit 2
fi
export TAG="$1" VERSION="${1#v}"
cd "$2"
perl -pi -e 's/^(\s+version: )v\d+\.\d+\.\d+$/$1$ENV{TAG}/; s/^(\s+test "\$INSTALLED" = )\d+\.\d+\.\d+$/$1$ENV{VERSION}/' .github/workflows/ci.yml
perl -pi -e 's/(uses: pulkitxm\/rasp@)v\d+\.\d+\.\d+$/$1$ENV{TAG}/' .github/workflows/rasp.yml
for expected in "ci.yml:version: $TAG" "ci.yml:test \"\$INSTALLED\" = $VERSION" "rasp.yml:uses: pulkitxm/rasp@$TAG"; do
  if ! grep -qF -- "${expected#*:}" ".github/workflows/${expected%%:*}"; then
    echo "scripts/pin-release.sh: .github/workflows/${expected%%:*} has no line to pin to '${expected#*:}'" >&2
    exit 1
  fi
done
