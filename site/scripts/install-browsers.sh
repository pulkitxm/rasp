#!/usr/bin/env bash
set -euo pipefail

mirrors="${APT_MIRRORS:-/etc/apt/apt-mirrors.txt}"
node="$(command -v node)"
cli=node_modules/playwright-core/cli.js

for try in 1 2 3; do
  if sudo timeout --kill-after 10 "${PACKAGES_LIMIT:-180}" "$node" "$cli" install-deps "$@" &&
    timeout --kill-after 10 "${BROWSERS_LIMIT:-60}" "$node" "$cli" install "$@"; then
    exit 0
  fi
  echo "::warning::Try $try of 3 to install $* failed or took too long"
  sudo dpkg --configure -a || true
  if grep -qsv 'azure\.' "$mirrors"; then
    sudo sed -i '/azure\./d' "$mirrors"
  fi
done
echo "::error::$* could not be installed in three tries"
exit 1
