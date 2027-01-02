# Work report: steadier tools 2

In progress. Eight commits of `trial-growth` sit on `5a9b02bfe` (one-settings-file-and-more-rules), in their old order and with their messages.

## Proven so far

- The pause tests of Dart, C, Kotlin, Buf and TFLint and the idle part of the Kotlin test ran for the first time and pass on Linux.
- With the old clock put back, in two ways (the shared clock counts a pause in full; the old source of each crate), each of the four pause tests fails.
- The idle part of the Kotlin test fails on its own when a limit starts from the last look at the clock instead of from now.
- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and the same with `--no-default-features` are clean on Linux.
- A limit of 10 seconds no longer takes the short path of the SQL runner (below 10 s it asks each folder once before the clock starts). Two other tests of `tests/sql_crash.rs` still run with 5 seconds and keep that path tested.

## Traps

- A release build of the main crate needs over 6 GB of memory and 13 minutes on one core. Two at once beside a test build were killed for lack of memory in a container with 16 GB, so compare the hashes of two programs before you compare their speed.

## Open

- Lock or atomic number for the clock, instruction counts, planted faults for the changed limits, macOS, starts side by side on macOS.
