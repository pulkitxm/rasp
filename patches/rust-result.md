# Part rust: result

Truth: `cargo clippy --workspace --all-targets --keep-going --message-format=json --offline` in each workspace of a copy of the project, with its own target folder.
Compared: path, line, column, rule, severity, message, and the verdict. rasp was the release build of the base for the sweep.

## Repairs (branch part-rust)
1. 4b431a17 Report the crates that a changed crate breaks (fault found by the coordinator, rule as decided).
2. 26325215 Read clippy settings that come after the first run.

Final commits: clippy --all-targets -D warnings clean. rust_unchecked 90, honest_lint_real 65, rust_parity 56, result_cache 27, rust_killed_fix 7, lint_rust_workspaces 3, lint_cache 1, all passed. No existing test was changed.
Real project: another parameter type in percent_encoding of rust-url breaks url; clippy has 11 new errors, and rasp shows 11 for the folder, the file, --changed and the whole project.

## Mistake
My preparation ran cargo in projects whose toolchain file asks for rust-src. rustup then updated the shared stable from 1.100 to 1.101.0. I did not put it back. All later runs had their own RUSTUP_HOME and RUSTUP_AUTO_INSTALL=0.

Planted: 15 of the 230 are behind cfg(windows), where clippy reports nothing and rasp must not either.

## Open
- A source file replaced by one with an older time (mv, cp -p, unpacking) is not checked again: rasp says clean. Cargo by hand does too. Reproduction: lint a crate, write an error into src/lib.rs, `touch -d '1 hour ago' src/lib.rs`, lint again.
- A lint that is only denied, in code generated into OUT_DIR: clippy fails, rasp exits 0 with a note, also for the whole project.
- One error is shown twice when two workspaces compile a file and rustc words the type differently (httparse with fuzz).
- A run on one file asks only the workspace of the file. Errors that another workspace has in it are shown by the whole run only (trybuild with fuzz).
- rasp was not measured for instructions.
- Not done: cc-rs, crossbeam, anstyle, pest, rustlings, prost, cxx, hashes, clap (time). The sweep was not repeated with the repaired program. The daemon, and macOS and Windows, were not tested.

## Judged, no fault
- file:* lines below: the failure is elsewhere and told in a note, or one of the two cases above.
- proc-macro-workshop: cargo cannot read .template/Cargo.toml, rasp says so and exits 2.
- An out of date Cargo.lock is reported as cargo/lockfile (documented).

## Projects

| project | rust files | findings tool/rasp cold | planted/found | comparisons | differing |
|---|---|---|---|---|---|
| anyhow | 37 | 0 (0 errors) / 0 (0) | 11/11 | 36 | - |
| bitflags | 107 | 7 (1 errors) / 7 (1) | 10/10 | 33 | - |
| byteorder | 3 | 71 (1 errors) / 71 (1) | 3/3 | 12 | - |
| bytes | 35 | 37 (4 errors) / 37 (4) | 11/11 | 36 | file:windows:src/buf/limit.rs |
| hashbrown | 39 | 0 (0 errors) / 0 (0) | 11/11 | 36 | - |
| hexyl | 7 | 2 (0 errors) / 2 (0) | 7/7 | 24 | - |
| http | 36 | 27 (20 errors) / 27 (20) | 10/10 | 33 | - |
| httparse | 17 | 3 (0 errors) / 3 (0) | 10/10 | 33 | file:field:src/simd/swar.rs, file:generic:src/simd/runtime.rs |
| indexmap | 36 | 2 (2 errors) / 2 (2) | 11/11 | 36 | - |
| inventory | 11 | 0 (0 errors) / 0 (0) | 3/3 | 12 | - |
| itertools | 77 | 0 (0 errors) / 0 (0) | 11/11 | 36 | - |
| itoa | 5 | 0 (0 errors) / 0 (0) | 4/4 | 15 | - |
| linkme | 33 | 1 (0 errors) / 1 (0) | 11/11 | 36 | file:windows:impl/src/linker.rs |
| log | 13 | 11 (0 errors) / 11 (0) | 7/7 | 24 | - |
| memchr | 64 | 246 (0 errors) / 246 (0) | 4/4 | 22 | - |
| mio | 82 | 0 (0 errors) / 0 (0) | 10/10 | 33 | - |
| num-traits | 21 | 408 (4 errors) / 408 (4) | 10/10 | 33 | - |
| once_cell | 20 | 15 (0 errors) / 15 (0) | 7/7 | 24 | - |
| proc-macro-workshop | 60 | 5 (0 errors) / 5 (0) | 8/8 | 27 | cold, minus:field:seq/src/lib.rs, end |
| rand | 44 | 0 (0 errors) / 0 (0) | 11/11 | 36 | - |
| rust-ansi-term | 12 | 25 (1 errors) / 25 (1) | 9/9 | 30 | file:windows:src/lib.rs |
| rust-ordered-float | 4 | 0 (0 errors) / 0 (0) | 2/2 | 9 | - |
| rust-smallvec | 58 | 2 (2 errors) / 2 (2) | 11/11 | 36 | - |
| rust-url | 31 | 6 (0 errors) / 6 (0) | 4/4 | 22 | - |
| thiserror | 72 | 0 (0 errors) / 0 (0) | 11/11 | 36 | - |
| trybuild | 63 | 7 (1 errors) / 7 (1) | 11/11 | 36 | file:type:src/tests.rs |
| walkdir | 47 | 72 (1 errors) / 72 (1) | 11/11 | 36 | file:windows:src/metadata.rs |
| winapi-util | 5 | 0 (0 errors) / 0 (0) | 1/1 | 6 | - |

28 projects, 788 comparisons, 230 planted, 230 found alike, 10 differing lines
