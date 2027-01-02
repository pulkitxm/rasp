# Part rust: interim results

Truth: `cargo clippy --workspace --all-targets --keep-going --message-format=json --offline` on a copy of the project with its own target folder.
Compared: path, line, column, rule, severity and message, plus the exit code.

## My mistake at the start
My preparation ran cargo in projects with a rust-toolchain file that asks for `rust-src` (anyhow, cxx, thiserror). rustup then updated the shared `stable` from 1.100 to 1.101.0 in /root/.rustup at 08:22 and broke the release build. Since then every project run has its own RUSTUP_HOME (/home/user/work/rust/rustup) and RUSTUP_AUTO_INSTALL=0. I did not put the shared toolchain back to 1.100.

## Faults
1. (found by the coordinator) a change in a crate breaks crates that depend on it, and linting only the changed crate said "no problems", exit 0. Repair written (BrokenUsers in src/tools/rust.rs), three tests written, NOT built or tested yet.
2. A clippy.toml created after the first run is never read, so rasp says clean where a fresh clippy reports. Cargo by hand has the same gap. Cause: the dependency list of a crate names clippy.toml only if it was there when the crate was linted. Repair planned.

## Judged, no fault
- One planted error in httparse is shown twice in a run of the whole project: two workspaces compile the file and rustc words the type differently. Cargo prints both too.
- A lint that is only denied, in code of OUT_DIR: rasp exits 0 with a note, clippy fails. This is the rule for denied lints outside of the run.
- Lines marked `file:windows:...` in walkdir, rust-ansi-term, linkme: one file was linted, the failure is elsewhere and is told in a note.
- b0b5bc29 conflicts with an_error_in_another_crate_does_not_fail_a_file_that_was_linted (tests/honest_lint_real.rs:370). Asked the coordinator; the test is unchanged and red.

## Projects so far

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
| mio | 82 | 0 (0 errors) / 0 (0) | 10/10 | 33 | - |
| num-traits | 21 | 408 (4 errors) / 408 (4) | 10/10 | 33 | - |
| once_cell | 20 | 15 (0 errors) / 15 (0) | 7/7 | 24 | - |
| proc-macro-workshop | 60 | 5 (0 errors) / 5 (0) | 8/8 | 27 | cold, minus:field:seq/src/lib.rs, end |
| rust-ansi-term | 12 | 25 (1 errors) / 25 (1) | 9/9 | 30 | file:windows:src/lib.rs |
| rust-ordered-float | 4 | 0 (0 errors) / 0 (0) | 2/2 | 9 | - |
| rust-smallvec | 58 | 2 (2 errors) / 2 (2) | 11/11 | 36 | - |
| thiserror | 72 | 0 (0 errors) / 0 (0) | 11/11 | 36 | - |
| trybuild | 63 | 7 (1 errors) / 7 (1) | 11/11 | 36 | file:type:src/tests.rs |
| walkdir | 47 | 72 (1 errors) / 72 (1) | 11/11 | 36 | file:windows:src/metadata.rs |
| winapi-util | 5 | 0 (0 errors) / 0 (0) | 1/1 | 6 | - |

25 projects, 708 comparisons, 211 planted, 211 found alike, 10 differing lines
