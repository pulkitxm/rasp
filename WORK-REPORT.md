# Work report: steadier tools 2

In progress. Eight commits of `trial-growth` sit on `5a9b02bfe` (one-settings-file-and-more-rules), in their old order and with their messages.

## Proven so far

- The pause tests of Dart, C, Kotlin, Buf and TFLint and the idle part of the Kotlin test ran for the first time and pass on Linux.
- With the old clock put back, in two ways (the shared clock counts a pause in full; the old source of each crate), each of the four pause tests fails.
- The idle part of the Kotlin test fails on its own when a limit starts from the last look at the clock instead of from now.
- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and the same with `--no-default-features` are clean on Linux.
- A limit of 10 seconds no longer takes the short path of the SQL runner (below 10 s it asks each folder once before the clock starts). Two other tests of `tests/sql_crash.rs` still run with 5 seconds and keep that path tested.
- The clock: with a lock, Kotlin formatting on 4 processors took 4.54 percent longer (95 percent range +3.57 to +5.58, 40 rounds); a second run gave 4.20 percent for the atomic number (2.69 to 5.24). C, Buf and Dart showed no clear difference. The atomic number is taken. It had a race (after a pause, one thread could see time go back by 200 ms or to 0); that is repaired, and `crates/rasp-write/tests/watched.rs` finds the old version in 3 of 3 runs.
- Instructions of every command: within 0.1 percent of the base, `check tsx cold` 43.5 percent fewer.
- Whole suite and the tests that take a permission away as a user that is not root: see the end.
- The parity tests against other programs need the pinned versions: Prettier 3.10.3 (the container had 3.10.2: one test fails with it, 113 pass with 3.10.3), knip and vulture (not installed: all pass once they are). Four tests of `tests/grep_parity.rs` fail with the ripgrep of the container, with the same arguments with the program of the base.

## Traps

- A release build of the main crate needs over 6 GB of memory and 13 minutes on one core. Two at once beside a test build were killed for lack of memory in a container with 16 GB, so compare the hashes of two programs before you compare their speed.

## Open

- macOS and starts side by side on macOS.
