# Work report: a first look that called a crate clean which has two findings (FLK)

## How the finish line was reached

The cause is found, four tests bring it about every time, and it is repaired.

`rasp watch` starts one run over the whole project, its first look. While that
run works, `rasp watch` already reads events. Every file that an event names, or
that lies in a folder that an event names as new or renamed, is put on a list of
touched files. When the first look ended, all findings in touched files were
thrown away, because a second run would look at those files again. The summary was
printed all the same, before that second run: `0 remaining, checked the whole
project`, with a green mark and without a word about the files left open.

In the failed test the folder `src` was made a moment before the watch began.
macOS tells such an event late. "`src` was made" touches every file in `src`, so
both findings were thrown away: 0 remaining after 477 ms, which is the usual time
of a real clippy, and no error. This is the only way found that gives exactly this
output. It was not seen on a Mac itself; see "What could not be tried".

The late event is not needed for the fault: any save during the first look
gave the same clean summary, on every system.

## Faults and fixes, one commit each

1. **Findings of touched files were thrown away and the first look was called
   clean.** The first look now ends only when every linted file and every config
   that was touched meanwhile is checked again. Until then `rasp watch` prints no
   "checked the whole project". When something was really saved and other files
   have findings, it shows those at once with "still linting, checked what did not
   change". Failures of the first run are kept for the final summary.
2. **A new file whose findings were found, and whose event had not come yet, was
   left out without a word** (`0 remaining, checked 1 file`, also in the first
   look of `rasp check`). `rasp watch` now looks at such a file at once.
3. **`rasp lint` called a crate clean of which clippy compiled nothing.** Two
   ways: a cargo that ends with 0 and reports no compiled crate is now the failure
   "it compiled nothing" with exit code 2. A real crate in which nothing is due,
   for instance a single program with `required-features`, got `no problems,
   checked 1 file` with a needless return in it. Its files are now named as "not
   compiled by any target of its package here"; the exit code stays 0.

## What was ruled out, and how

A stand-in for cargo in `RASP_CARGO`, for a crate with two needless returns:

| cargo clippy | before | after |
| --- | --- | --- |
| ends with 0 and prints nothing | failure | failure |
| ends with 0, only `build-finished` | **clean** | failure |
| ends with 0, `build-finished` with `success: false` | **clean** | failure |
| ends with 0, only a crate from the registry | **clean** | failure |
| ends with 0, text that is no report | failure | failure |
| ends with 101, `build-finished` only | failure | failure |
| report without its last line, exit code 0 | failure, 2 findings | the same |
| killed before the first line | failure | failure |
| killed after a part of the report | failure, 1 finding | the same |
| killed after the whole report | failure, 2 findings | the same |
| cannot get the lock of the package cache | failure | failure |
| rustup says that clippy is not installed | failure | failure |
| program behind it is gone (being replaced) | failure | failure |
| ended with 129 like a hangup | failure | failure |
| removes itself after the metadata | 2 findings | 2 findings |
| target folder is removed after the run | 2 findings | 2 findings |
| waits for the lock of a target folder | waits | waits |

* A first look that is given up: it is never given up for an event, only when
  rasp stops or the project root moves, and then no summary is printed.
* `Cargo.lock` written by the first look: its event is held back until the first
  summary is printed, so it hides nothing.
* The other linters that run another program: the test
  `a_linter_that_gives_no_answer_never_means_no_problems` already covers crash,
  kill, silence, half a report and odd exit codes for 13 of them. A valid but empty
  report was tried by hand for RuboCop, go vet, lychee and ShellCheck: RuboCop and
  go vet name the file as left out, lychee is a failure, ShellCheck's empty report
  is what it prints for a clean file. buf, mago, clang-tidy and dart print nothing
  when all is well, so silence with exit code 0 cannot be told from a clean run.
* The faults 1 and 2 were in the code that all linters share; one test shows
  fault 1 with ShellCheck.

## Choices

* A first look that has to wait for touched files prints no summary at all when it
  has nothing to show, instead of a green one. The old text "checked the whole
  project" is kept for the moment when it is true.
* A crate in which nothing is due keeps exit code 0, because a program that waits
  for a feature is no fault. Its files are named as not compiled instead. A first
  version of the repair called it a failure; that was wrong and was changed.
* `origin/main` holds the same content as `origin/train-66`, so the branch stands
  on `origin/main`.

## The other branches

* `origin/wip-land-65` has the same fault: at `aa0966930` the four tests of
  `tests/watch/first_look.rs` fail without the repair and pass with it. The three
  commits were tried on it again at `1743fc1f3`. Two places conflict:
  * `finish_job` in `src/watch/mod.rs`: the line becomes
    `if says_nothing && self.shown == self.counts() {`, without `!first`.
  * `tests/watch/main.rs`: keep both `mod first_look;` and `mod late_events;`, each
    below its own `#[cfg(unix)]`.

  The branch moved to `45640e158` afterwards, by a merge of `main`. The same two
  places conflict there; the tests were not run again on it.
* `origin/rust-lint-far` at `ae55f5ea5` conflicts in one place of
  `src/tools/rust.rs`: keep its three statements and put
  `run.doubt_an_empty_answer(&output, packages);` below them. This was read from a
  trial merge, not built.

## Numbers

* The five tests around the fault (the one that failed in PR 1017 and the four new
  ones), 2000 runs, 16 at once, all cores busy, 128 open files allowed: 2000
  passed, 0 failed.
* The two new tests of `tests/honest_lint_real.rs`, 30 runs on busy cores: 30
  passed.
* `rasp lint` waited 6 s while the locks of a target folder were held, and then
  gave the right answer.
* `scripts/bench.py count --limit 3`, built as in the job "No command gets slower":
  passed. The largest change is `lint warm`, 57,163,948 to 57,875,893
  instructions, +1.2%. Every other command is within 0.1%. The program grows from
  163,285,664 to 163,294,768 bytes.

## Checks

* `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
* `scripts/clippy-elsewhere.py`, the way of CI to check other systems, for
  `x86_64-pc-windows-msvc` and `aarch64-apple-darwin`: exit code 0. A plain
  `cargo check --target x86_64-pc-windows-msvc` fails here, because a dependency
  needs a C compiler for Windows.
* All tests of the workspace with the final code, in parts that ran side by side
  (the 647 test files of `rasp-cli` in three, the programs, the other crates, the
  documentation), all cores busy: 8955 passed, 99 failed, 34 ignored. None of the
  99 comes from this change, see below. `tests/watch` as a whole in that run: 84
  passed, 0 failed, 1 ignored.
* Not as root, with a user made for it: `honest_files` 26, `hostile_trees` 4,
  `fmt_unchecked` 23, `scoped_files` 5, `daemon` 32, `java_closed_files` 4,
  `sql_dialects` 165, `ci_linters` 19, `ruby_built_in` 50, all passed. Of the unix
  tests of `tests/watch` 25 passed and 1 failed, see below.
* On `origin/wip-land-65` at `1743fc1f3` with the three commits: `watch` 93 passed
  and 1 ignored, `honest_lint_real` 13, `honest_lint`, `rust_unchecked` and
  `file_changed_while_running` 143, none failed.

## Every test that failed, and why

"Old" is the program before this change, run by the same test.

* The four tests of `tests/watch/first_look.rs` and
  `a_clippy_that_ends_well_and_compiled_nothing_is_a_failure` fail on the old
  program. That is what they are for.
* 27 `matches_knip_*` tests, `matches_vulture` and the 61 tests of
  `tests/oxlint_parity.rs`: knip, vulture and oxlint are not installed here, and
  the tests say so.
* `colors`, `errors_and_special_modes`, `filtering_and_walking`, `output_shapes`
  (`grep_parity`), `every_output_format_matches`,
  `fixes_and_noqa_rewrite_files_identically`, `stdin_and_explain_match`
  (`ruff_parity`) and `only_a_blank_line_after_a_node_stays_a_blank_line`
  (`fmt_js_unformatted`): they compare with ripgrep, ruff and prettier, and fail on
  the old program too. The likely reason is the versions installed here (ripgrep
  14.1.0, ruff 0.16.9, prettier 3.10.2); that was not looked into.
* `the_scripts_of_one_file_share_a_time_limit`: failed once while builds and other
  tests kept the cores busy, it has a time limit. Alone it passes, old and new.
* `cargo_ends_with_rasp_and_leaves_no_lockfile`: a mistake of the run. It was
  started with `nohup`, which makes programs ignore a hangup, and the test sends
  one. The old program fails the same way under it; started normally it passes, 3
  of 3.
* `unix::a_fix_that_could_not_be_taken_out_is_named`, only as the other user: cargo
  lies in the folder of root, which that user cannot read. It passes as root.
* `tests/daemon.rs` as the other user failed at first, because the folder for
  temporary files belonged to root. With write access to it all 32 pass.
* `a_file_that_is_made_just_before_the_first_look_is_not_left_out_of_it` failed
  while it was written: its thread that fills the pipe stopped at a closed pipe.
  The test was repaired before it was committed.

## What could not be tried

* No Mac was at hand. That a late event of macOS hid the two findings of PR 1017
  is concluded from the output and shown by bringing about the same moment on
  Linux; it was not seen on a Mac. The macOS and Windows code was only linted.
* A valid but empty report of ktlint and checkstyle: their programs are not
  installed here.
* A new script that is made in the milliseconds between the listing of a job and
  the walk of the program it starts is left out until its event comes, which then
  corrects the result. No test could bring this about, so it was left as it is.
* When a compiled crate has no list of the files it read, rasp still takes its
  files as read.

FIX READY b9bd10316f9832485e25219af1e8aff346563c17
