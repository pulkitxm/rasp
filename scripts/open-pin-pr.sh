#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 3 ]; then
  echo "usage: scripts/open-pin-pr.sh <tag> <pinned checkout of main> <dry run: true or false>" >&2
  exit 2
fi
tag="$1" checkout="$2" dry_run="$3"
here="$(dirname "$0")"
force=()
summary="${GITHUB_STEP_SUMMARY:-/dev/null}"
files=(.github/workflows/ci.yml .github/workflows/rasp.yml)

branch="pin-$tag"
if [ "$dry_run" = false ]; then
  older=0
  "$here/is-latest.sh" "$tag" || older=$?
  if [ "$older" = 3 ]; then
    exit 0
  elif [ "$older" != 0 ]; then
    exit "$older"
  fi
  if git -C "$checkout" diff --quiet; then
    echo "CI and the reusable workflow already use $tag" | tee -a "$summary"
    exit 0
  fi
  open="$(gh api "repos/$GITHUB_REPOSITORY/pulls?state=open&head=${GITHUB_REPOSITORY%/*}:$branch" --jq '.[0].html_url // empty')"
  if [ -n "$open" ]; then
    echo "$open is already open, so its branch is left alone" | tee -a "$summary"
    exit 0
  fi
else
  branch="dry-run/pin-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"
  force=(--even-if-unchanged)
fi

base="$(git -C "$checkout" rev-parse HEAD)"
refs="repos/$GITHUB_REPOSITORY/git/refs"
if ! gh api "repos/$GITHUB_REPOSITORY/git/ref/heads/$branch" >/dev/null 2>&1; then
  gh api -X POST "$refs" -f "ref=refs/heads/$branch" -f "sha=$base" >/dev/null
fi
if [ "$dry_run" != false ]; then
  trap 'gh api -X DELETE "$refs/heads/$branch"' EXIT
fi
for file in "${files[@]}"; do
  "$here/commit-file.sh" "$GITHUB_REPOSITORY" "$branch" "$file" "$checkout/$file" "Pin $(basename "$file") to $tag" ${force[@]+"${force[@]}"}
done

title="Pin CI and the reusable workflow to $tag"
if [ "$dry_run" != false ]; then
  echo "dry run: would open \"$title\" from $branch" | tee -a "$summary"
  exit 0
fi
url="$(gh api -X POST "repos/$GITHUB_REPOSITORY/pulls" -f base=main -f "head=$branch" -f "title=$title" \
  -f "body=CI and the reusable rasp workflow now install $tag." --jq .html_url)"
echo "$url" | tee -a "$summary"
