#!/bin/bash
# binary: a shared alias whose list differs inside and outside
B=$1; D=$(mktemp -d "${TMPDIR:-$HOME}/wrongXXXX"); cd $D; git init -q .; export RASP_CACHE_DIR= ; unset RASP_CACHE_DIR
w() { mkdir -p $(dirname $1); printf '%s\n' "$2" > $1; }
w package.json '{ "private": true, "workspaces": ["libs/*"] }'
w rasp.toml $'[tasks.test]\nrun = "git --version"\ncache = true\nworkspaces = true'
for l in p q s t; do w libs/$l/package.json "{ \"name\": \"$l\" }"; done
w libs/p/tsconfig.json '{ "compilerOptions": { "baseUrl": ".", "paths": { "@z/*": ["../*/x.ts"], "@s": ["../s/foo/x.ts"], "@t": ["../t/src/index.ts"] } } }'
w libs/q/tsconfig.json '{ "extends": "../p/tsconfig.json" }'
w libs/p/src/index.ts 'import "@z/s/foo";'
w libs/q/src/index.ts 'import "@s";'
w libs/s/foo/x.ts 'import "@t";'
w libs/t/src/index.ts 'export const t = 1;'
keys() { $B plan ${1:-test} --json | python3 -c "
import json,sys
v=json.load(sys.stdin); n=v.get('nodes') or v.get('tasks')
print('$2',{x['package']:(x['status'],(x['key'] or '-')[:8]) for x in n})"; }
keys test before; $B run test > /dev/null 2>&1; keys test after-run
$B run test 2>&1 | grep -E 'test#q'; $B run test 2>&1 | grep -E 'test#q'; $B run test -j 1 2>&1 | grep -E 'test#q'; echo -- change
w libs/t/src/index.ts 'export const t = 2;'
keys test t-changed
$B run test 2>&1 | grep -E 'test#q'; $B run test 2>&1 | grep -E 'test#q'
cd /; rm -rf $D
