# Work report: steadier tools 2

In progress. Eight commits of `trial-growth` sit on `5a9b02bfe` (one-settings-file-and-more-rules), in their old order and with their messages.

## Proven so far

- The pause tests of Dart, C, Kotlin, Buf and TFLint and the idle part of the Kotlin test ran for the first time and pass on Linux.
- With the old clock put back, in two ways (the shared clock counts a pause in full; the old source of each crate), each of the four pause tests fails.
- The idle part of the Kotlin test fails on its own when a limit starts from the last look at the clock instead of from now.
- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and the same with `--no-default-features` are clean on Linux.
- A limit of 10 seconds no longer takes the short path of the SQL runner (below 10 s it asks each folder once before the clock starts). Two other tests of `tests/sql_crash.rs` still run with 5 seconds and keep that path tested.
- The clock: with a lock, Kotlin formatting on 4 processors took 4.54 percent longer (95 percent range +3.57 to +5.58, 40 rounds); a second run gave 4.20 percent for the atomic number (2.69 to 5.24). C, Buf and Dart showed no clear difference. The atomic number is taken. It had a race (after a pause, one thread could see time go back by 200 ms or to 0); that is repaired, and `crates/rasp-write/tests/watched.rs` finds the old version in 3 of 3 runs.
- Instructions of every command, counted again after the last repair: within 0.1 percent of the base; `fmt rust` 1.3 percent and `check tsx cold` 43.5 percent fewer. The program is 32 KB larger (199,070,624 to 199,102,864 bytes).
- `cargo test --workspace --no-fail-fast`: 960 result lines. What failed on the first pass failed for lack of a program or its version in the container, and was run again:
  - 28 tests of `deadcode_*` want knip and vulture, which were not installed: all pass with them.
  - `fmt_js_unformatted`: one test fails beside Prettier 3.10.2, all 113 pass beside the pinned 3.10.3.
  - `ruff_parity`: 3 tests fail beside ruff 0.16.9, all 7 pass beside 0.17.7.
  - `oxlint_parity`: wants oxlint 1.98.0. With it 61 pass and `help` and `help_short` fail, and the same two fail with the program of the base.
  - `grep_parity`: 4 tests fail beside the ripgrep of the container, with the same arguments with the program of the base.
- The 130 test files that take a permission away, run as a user that is not root: all pass, apart from the four of `grep_parity` above and two tests that start the cargo of the user that built them.
- `runs_the_rules_that_each_preset_selects` of the TFLint crate takes 98.4 seconds with the base and 99.0 with this branch in the same folder (it reads the whole checkout around it, and 1.3 seconds outside of one).

## Review notes that came while this ran (`READ-FIRST.md` on `wip-steadier-tools-2`)

Each point was checked against the code before anything was changed.

- Right, repaired: the SQL helper and Node (for a config in JavaScript) still counted a pause of rasp (`src/child/served.rs`, `src/child/listen.rs`). Two new tests in `src/child/pause_tests.rs` fail with the old clock.
- Right, repaired: an editor job that waits for another tool could pass for working. Beside 86 processes rasp used 0.68 percent of a processor only to look after a hanging tool, and 1 percent passed for work. Such a job keeps its 5 minutes again, without pauses. A new test fails without it.
- Right, repaired: the test with 500 changes passes with the old wait too. A new test sends a change in two parts and fails with the old wait.
- Right, repaired: a test that fails between stopping and waking a process no longer leaves it stopped.
- Not done: taking out the commit that raises the limits of two tests. It is one of the eight commits of this task, its planted faults are still found, and a clock that asks whether the disk stands still is a change of its own.
- Not done: waiting for `.git/index.lock` in watch. No change is lost today, only an extra run is possible.
- Not done: moving onto `wip-settings-with-all-reviews`. The task names `one-settings-file-and-more-rules` as the base.

## Traps

- A release build of the main crate needs over 6 GB of memory and 13 minutes on one core. Two at once beside a test build were killed for lack of memory in a container with 16 GB, so compare the hashes of two programs before you compare their speed.

## Open

- State at 13:16 UTC: the first macOS run builds the tests, the second run of the whole suite on Linux is nearly done.
- macOS and starts side by side on macOS.
