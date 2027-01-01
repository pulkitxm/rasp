#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
repo=pulkitxm/rasp
sha="$(git -C "$root" rev-parse HEAD)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

state=
for _ in $(seq 240); do
  state="$(gh run list --repo "$repo" --workflow site.yml --branch main --commit "$sha" --limit 1 --json databaseId,status,conclusion --jq '.[]|"\(.databaseId) \(.status) \(.conclusion)"' || true)"
  case "$state" in
    *" completed "*) break ;;
  esac
  sleep 30
done
case "$state" in
  *" completed success") ;;
  *)
    echo "the Site workflow has no green run for $sha: ${state:-none}" >&2
    exit 1
    ;;
esac

gh run download "${state%% *}" --repo "$repo" --name github-pages --dir "$work"
rm -rf "$root/site/dist"
mkdir -p "$root/site/dist"
tar -xf "$work/artifact.tar" -C "$root/site/dist"
test -s "$root/site/dist/docs/index.html"
echo "site/dist is the site that CI tested for ${sha:0:9}"
