#!/usr/bin/env bash
set -euo pipefail

cd target/llvm-cov-target
shopt -s nullglob
export LLVM_PROFILE_FILE=$PWD/rasp-%4m.profraw

rm -f ./*.profraw
for _ in {1..400}; do
  debug/rasp --version >/dev/null
  files=(rasp-*_[0-3].profraw)
  if [ "${#files[@]}" = 4 ]; then
    exit
  fi
done
echo "only ${#files[@]} of the 4 files for the counts were written" >&2
exit 1
