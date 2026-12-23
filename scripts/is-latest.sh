#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 1 ]; then
  echo "usage: scripts/is-latest.sh <tag>" >&2
  exit 2
fi
latest="$(gh api "repos/$GITHUB_REPOSITORY/releases/latest" --jq .tag_name)"
if [ "$(printf '%s\n' "$1" "$latest" | sort -V | tail -n 1)" != "$1" ]; then
  echo "::notice title=Release follow-up::$1 is older than the latest release $latest, so nothing is changed"
  exit 3
fi
