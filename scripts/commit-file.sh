#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 5 ]; then
  echo "usage: scripts/commit-file.sh <owner/repo> <branch> <path in repo> <local file> <message>" >&2
  exit 2
fi
repo="$1"
branch="$2"
path="$3"
file="$4"
message="$5"

if ! [ -s "$file" ]; then
  echo "$file is missing or empty" >&2
  exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

sha="$(gh api "repos/$repo/git/trees/$branch?recursive=1" --jq ".tree[] | select(.path == \"$path\") | .sha")"
if [ -n "$sha" ] && [ "$sha" = "$(git hash-object --no-filters "$file")" ]; then
  echo "$repo: $path on $branch is already current" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
  exit 0
fi

jq -n --arg message "$message" --arg branch "$branch" --arg sha "$sha" --rawfile content <(base64 <"$file" | tr -d '\n') \
  '{message: $message, branch: $branch, content: $content} + (if $sha == "" then {} else {sha: $sha} end)' >"$work/request.json"
url="$(gh api -X PUT "repos/$repo/contents/$path" --input "$work/request.json" --jq .commit.html_url)"
echo "$repo: $message, $url" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
