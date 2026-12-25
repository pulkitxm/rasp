# Notes

Decisions on this branch that somebody may want to change.

## C files with many `#if` branches

- Only `lib/common/xxhash.h` made `rasp fmt --check` slow on zstd. clang-format reads a file once for every combination of its branches, and this header has 3,360 of them. The formatter in `rasp-cfamily` did the same. Many of those runs show the same code as an earlier one, so it leaves them out now.
- One run on 11,643 files of 24 public repositories printed the same bytes before and after.
- The test guards the speed with a file of 16 million combinations and a limit of 60 seconds. Such a file never finished before.

## Shell

- shfmt already reads a script without a `#!` line as bash, and says nothing about it. rasp does the same and prints no note, because nothing had to be tried again.
- The two scripts of mattermost-mobile that fail start with `#!/bin/sh` and use `[[ ]]`. They still fail, as with shfmt. The message now says which line to change.

## GraphQL

- `movie_insert.gql` of flutterfire holds only comments. Prettier 3.10.3 rejects it too. rasp leaves it as it is, names it as skipped and ends with 0, or with 2 in strict mode, as for every other file that it could not format. In a project that uses Biome it is formatted, because Biome formats such files.

## Startup

- `rasp loc` still reads `rasp.toml`, because `[loc]` lives there.
- The test counts the memory pages that a run touches, on Linux only. `rasp fmt` touches many more than `rasp files`, `rasp loc` and `rasp grep`, which must stay close to `rasp --version`.
- Most of what is left before `main` in a glibc build is the dynamic loader, which applies 204,000 relocations. The released Linux builds are linked statically without them, so this is not changed here.
