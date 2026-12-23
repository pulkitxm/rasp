#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 6 ]; then
  echo "usage: scripts/publish-manifest.sh <owner/repo> <path in repo> <local file> <message> <tag> <dry run: true or false>" >&2
  exit 2
fi
repo="$1" path="$2" file="$3" message="$4" tag="$5" dry_run="$6"
here="$(dirname "$0")"
force=()

branch="$(gh api "repos/$repo" --jq .default_branch)"
if [ "$dry_run" = false ]; then
  older=0
  "$here/is-latest.sh" "$tag" || older=$?
  if [ "$older" = 3 ]; then
    exit 0
  elif [ "$older" != 0 ]; then
    exit "$older"
  fi
else
  base="$(gh api "repos/$repo/git/ref/heads/$branch" --jq .object.sha)"
  branch="dry-run/$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"
  gh api -X POST "repos/$repo/git/refs" -f "ref=refs/heads/$branch" -f "sha=$base" >/dev/null
  trap 'gh api -X DELETE "repos/$repo/git/refs/heads/$branch"' EXIT
  force=(--even-if-unchanged)
fi
"$here/commit-file.sh" "$repo" "$branch" "$path" "$file" "$message ${tag#v}" ${force[@]+"${force[@]}"}
