# Notes

Decisions on this branch that somebody may want to change.

## C files with many `#if` branches

- Only `lib/common/xxhash.h` made `rasp fmt --check` slow on zstd. clang-format reads a file once for every combination of its branches, and this header has 3,360 of them. The formatter in `rasp-cfamily` did the same.
- Many of those runs show the same code as an earlier one. rasp leaves them out, but only when all runs together would read more than 2,000,000 tokens. Leaving them out is not always neutral: in 65 of 25,600 random files made for this, a line that goes on in another branch moved by a column. Below the limit every run is done, so those files come out as before.
- The test guards the speed with a file of 16 million combinations and a limit of 60 seconds. Such a file never finished before.

## Shell

- shfmt already reads a script without a `#!` line as bash, and says nothing about it. rasp does the same and prints no note, because nothing had to be tried again.
- The two scripts of mattermost-mobile that fail start with `#!/bin/sh` and use `[[ ]]`. They still fail, as with shfmt. When the same script parses with a first line for bash, the message says to change that line.

## GraphQL

- `movie_insert.gql` of flutterfire holds only comments. Prettier 3.10.3 rejects it too. rasp leaves it as it is, counts it as skipped with a warning and ends with 0. A strict run ends with 2, because the layout of the comments was not checked. In a project that uses Biome it is formatted, because Biome formats such files.

## Startup

- `grep`, `files` and `loc` have their own copy of the parallel folder walk of the `ignore` crate 0.4.35, in `crates/rasp-grep/src/ignore`. The walk of the crate starts all threads at once and lets idle ones sleep for 1 ms at a time, which costs more than reading a small project. The copy starts a thread only when work waits for one. `fmt`, `lint` and the other commands still use the crate.
- `rasp loc` still reads `rasp.toml`, because `[loc]` lives there.
- The log lines of `rasp grep --debug` name the walker `rasp_grep::ignore::walk` now, not `ignore::walk`.
- The test in `tests/startup.rs` that counts memory pages, on Linux only, holds that the fast commands load no formatter and no linter. It does not notice small costs. Those have their own tests: the arguments in `src/cli/alone.rs`, the file types in `hiargs.rs` and the threads in `walk.rs`.
- Most of what is left before `main` in a glibc build is the dynamic loader, which applies 204,000 relocations. The released Linux builds are linked statically without them, so this is not changed here.
- Not done: on macOS, rasp links CoreServices only for `rasp lint --watch`, and Foundation, IOKit and libobjc without a use. Dropping them may save time before `main`. That needs a measurement on a Mac, and `--watch` would have to look at the files again and again instead of being told about changes.
