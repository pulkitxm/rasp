#!/usr/bin/env bash
set -euo pipefail

part=$1
out=$2
target=target/llvm-cov-target
profdata="$(rustc --print sysroot)/lib/rustlib/$(rustc --print host-tuple)/bin/llvm-profdata"

mkdir -p "$out"
find "$target" -maxdepth 1 -name '*.profraw' >"$out/counts"
"$profdata" merge -sparse -f "$out/counts" -o "$out/part-$part.profraw"
rm "$out/counts"

if [ "$part" != 1 ]; then
  exit
fi

export out
mapped() {
  objcopy --only-section=__llvm_covmap --only-section=__llvm_covfun --only-section=__llvm_prf_names "$1" "$out/objects/$1" 2>/dev/null
}
export -f mapped
out=$(cd "$out" && pwd)
cd "$target"
find debug -type f -perm -u+x -printf '%h\n' | sort -u | (cd "$out" && mkdir -p objects && cd objects && xargs -d '\n' mkdir -p)
find debug -type f -perm -u+x -print0 | xargs -0 -P "$(nproc)" -I {} bash -c 'mapped "$1"' _ {}
tar -C "$out/objects" -czf "$out/objects.tar.gz" .
rm -r "$out/objects"
