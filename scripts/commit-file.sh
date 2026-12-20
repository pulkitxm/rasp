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

current="$(gh api "repos/$repo/contents/$path?ref=$branch" --jq '{sha, content}' 2>/dev/null || true)"
sha=""
if [ -n "$current" ]; then
  sha="$(jq -r '.sha // empty' <<<"$current")"
fi
if [ -n "$sha" ] && [ "$force" != --even-if-unchanged ] &&
  cmp -s <(jq -r .content <<<"$current" | base64 -d) "$file"; then
  echo "$repo $path on $branch is already current"
  exit 0
fi

args=(-X PUT "repos/$repo/contents/$path" -f "message=$message" -f "branch=$branch" -f "content=$(base64 -w0 <"$file")")
if [ -n "$sha" ]; then
  args+=(-f "sha=$sha")
fi
commit="$(gh api "${args[@]}" --jq .commit.sha)"
gh api "repos/$repo/commits/$commit" \
  --jq '"\(.html_url) by \(.author.login // .commit.author.name), verified: \(.commit.verification.verified)"' |
  tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
