#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 5 ]; then
  echo "usage: scripts/pr-comment.sh <number> <marker> <login the token writes as> <body file> <footer>" >&2
  exit 2
fi
number="$1"
export COMMENT_MARKER="$2" COMMENT_AUTHOR="$3"
body="$4"
footer="$5"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

{
  echo "$COMMENT_MARKER"
  if [ "$(wc -c <"$body")" -gt 60000 ]; then
    head -c 60000 "$body" | sed '$d'
    echo
    echo "Shortened here; the job summary has all of it."
  else
    cat "$body"
  fi
  echo
  echo "$footer"
} >"$work/comment.md"

comments="repos/$GITHUB_REPOSITORY/issues"
existing="$(gh api --paginate "$comments/$number/comments?per_page=100" \
  --jq '.[] | select(.user.login == env.COMMENT_AUTHOR and (.body | startswith(env.COMMENT_MARKER))) | .id')"
if [ -n "$existing" ]; then
  gh api -X PATCH "$comments/comments/${existing%%$'\n'*}" -F "body=@$work/comment.md" --jq .html_url
else
  gh api -X POST "$comments/$number/comments" -F "body=@$work/comment.md" --jq .html_url
fi
