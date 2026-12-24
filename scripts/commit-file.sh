#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 5 ] && [ $# -ne 6 ]; then
  echo "usage: scripts/commit-file.sh <owner/repo> <branch> <path in repo> <local file> <message> [--even-if-unchanged]" >&2
  exit 2
fi
repo="$1"
branch="$2"
path="$3"
file="$4"
message="$5"
force="${6:-}"
if [ ! -f "$file" ] || [ ! -s "$file" ]; then
  echo "scripts/commit-file.sh: $file is missing or empty" >&2
  exit 1
fi
hash="$(git hash-object --no-filters "$file")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

sha=""
if found="$(gh api "repos/$repo/contents/$path?ref=$branch" --jq .sha 2>"$work/error")"; then
  sha="$found"
elif ! grep -q 'HTTP 404' "$work/error"; then
  cat "$work/error" >&2
  exit 1
fi
if [ "$force" != --even-if-unchanged ] && [ "$sha" = "$hash" ]; then
  echo "$repo $path on $branch is already current"
  exit 0
fi

base64 <"$file" | tr -d '\n' >"$work/content"
jq -n --arg message "$message" --arg branch "$branch" --arg sha "$sha" --rawfile content "$work/content" \
  '{message: $message, branch: $branch, content: $content} + (if $sha == "" then {} else {sha: $sha} end)' \
  >"$work/request"
commit="$(gh api -X PUT "repos/$repo/contents/$path" --input "$work/request" --jq .commit.sha)"
gh api "repos/$repo/commits/$commit" \
  --jq '"\(.html_url) by \(.author.login // .commit.author.name), verified: \(.commit.verification.verified)"' |
  tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
