#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 4 ]; then
  echo "usage: scripts/pr-comment.sh <number> <marker> <body file> <footer>" >&2
  exit 2
fi
number="$1"
export COMMENT_MARKER="$2"
body="$3"
footer="$4"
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
  --jq '.[] | select(.user.type == "Bot" and (.body | startswith(env.COMMENT_MARKER))) | .id')"
for id in $existing; do
  if gh api -X PATCH "$comments/comments/$id" -F "body=@$work/comment.md" --jq .html_url 2>"$work/error"; then
    exit 0
  fi
  cat "$work/error" >&2
  if ! grep -qE 'HTTP (403|404)' "$work/error"; then exit 1; fi
done
if [ -n "$existing" ] || [ "${COMMENT_ONLY_UPDATE:-false}" != true ]; then
  gh api -X POST "$comments/$number/comments" -F "body=@$work/comment.md" --jq .html_url
fi
