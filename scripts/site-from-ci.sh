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
latest="$(gh release view --repo "$repo" --json tagName --jq .tagName)"
carried="$(sed -n 's/^Version: \(.*\)-1$/v\1/p' "$root/site/dist/apt/dists/stable/main/binary-amd64/Packages")"
if [ "$carried" != "$latest" ]; then
  echo "the site that CI tested for ${sha:0:9} has the packages of ${carried:-no release}, the latest release is $latest; run the Site workflow on main once the release has its packages" >&2
  exit 1
fi
echo "site/dist is the site that CI tested for ${sha:0:9}"
