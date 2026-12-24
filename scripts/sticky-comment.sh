#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 3 ]; then
  echo "usage: scripts/sticky-comment.sh <pull request number> <marker> <markdown file>" >&2
  exit 2
fi
comments="repos/$GITHUB_REPOSITORY/issues/$1/comments"
export MARKER="<!-- $2 -->"
text="$3"
limit=60000

body="$(mktemp)"
error="$(mktemp)"
trap 'rm -f "$body" "$error"' EXIT
{
  echo "$MARKER"
  if [ "$(wc -c <"$text")" -le "$limit" ]; then
    cat "$text"
  else
    head -c "$limit" "$text" | sed '$d'
    echo
    echo "The rest is in the job summary."
  fi
} >"$body"

own='.[] | select(.user.type == "Bot" and (.body | startswith(env.MARKER))) | .id'
ids="$(gh api --paginate "$comments?per_page=100" --jq "$own")"
for id in $ids; do
  if gh api -X PATCH "repos/$GITHUB_REPOSITORY/issues/comments/$id" -F "body=@$body" --jq .html_url 2>"$error"; then
    exit 0
  fi
  cat "$error" >&2
  if ! grep -qE 'HTTP (403|404)' "$error"; then exit 1; fi
done
if [ -n "$ids" ] || [ "${ONLY_UPDATE:-false}" != true ]; then
  gh api -X POST "$comments" -F "body=@$body" --jq .html_url
fi
