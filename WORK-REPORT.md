# Every open pull request and every old branch: where its work is

## Unfinished

The session had to end before the last round of checks. **The code commit is 21e46c4e0. It is not proven in full, so this report has no line that calls it ready.**

- 21e46c4e0 merges `reviewed-74` (#1057, at 421eadd10), and with it `main` at 4678f0d3a, into the state d454d69ed, which was tested in full (see "Checks"). On 21e46c4e0 itself only this was run: `cargo fmt --all --check`, clean, and 199 tests of the area (all of `crash_proof`, `never_falsely_clean`, `cfamily_lint_parity`, `refused_threads`, `tool_downloads`, `tool_failures`, `shared_format_runs`, `unprepared_system`, the MDX tests and the new tests), all pass.
- To do on 21e46c4e0: the whole suite (stopped after 540 of 10,886 tests, with no failure but the known one of `dnf`), clippy with its Windows and macOS part, the build without the optional languages, the count of instructions, and the tests as a user that is not root.
- The new tests ran 11 times beside 6 busy loops, not 30 times. All 11 rounds passed, on d454d69ed.
- The names in the tables were looked up at the commits under "Commits that were read". `main`, #1055, #1056 and #1057 moved often today.

## In short

- `main` now holds train-69 (#1034), train-68 (#1046) and train-70 (#1051). The branches that were deleted meanwhile were compared once more with `main` and with the batches: every test of them is there, but one that starts a ktlint process, which no longer exists. Nothing was lost.
- All 35 open pull requests and 77 other branches are in the tables below, each with its batch, a counted proof and the names that can go.
- The numbered batches were joined into fewer branches while this was made. They hold everything that the numbered batches held:
  - **#1051 `train-70`, on `main` now**: land-70 and the reviews of land-67, 69 and 70. The 34 review tests that land-67 and land-69 left behind when they came to `main` are in here.
  - **#1055 `reviewed-71`**: land-65, 70 and 71 with their reviews.
  - **#1057 `reviewed-74`**: `reviewed-71` with land-72, 73 and 74 and the reviews of land-72 and 74.
  - **#1056 `train-75`**: land-75 on top of `train-70`.
- **Finished work that is in none of them and has to land by itself:**
  - **#1043 `leftover-formatters`: 496 tests with their fixes.** A trial merge has conflicts in many files with this branch (table below), so it should come last. It was not merged here.
  - **This branch, `open-pr-proof`**: the second half of #769 (`crash-proof-2`, 11 commits, 15 tests) and the repairs under "Faults and fixes". No other branch has numbers 1 to 4.
  - #1037 `release-notes` and `evidence-texts`: texts only.

## How to take this branch

`open-pr-proof` stands on top of `reviewed-74` (#1057) at 421eadd10 and contains `main` at 4678f0d3a. `git diff 421eadd10 21e46c4e0` shows all that it adds (33 files without the report). Merge it as a whole, after #1057 or together with it. The other session repaired many of the same faults of the join at the same time; where both had a repair, its version was taken, so many commits in the history of this branch no longer change anything.

Trial merges with 21e46c4e0, conflicts counted:

| With | Conflicts |
| --- | --- |
| `main` 4678f0d3a | 0 |
| `reviewed-71` f07714d65 | 0 |
| `reviewed-74` 421eadd10 | 0 |
| `train-75` cf042c9e0 | 31 |
| `leftover-formatters` 4953fef39 | 49 |

land-75 is not in this branch. Its tests were run in a trial merge, see "land-75 joined with the rest". That merge had two conflicts: `src/tools/proto.rs` needs `ProtobufLint::against` and both `NAME` and `LINTER` as `pub(super)`; `src/selection.rs` is settled in this branch already.

## What is not reached

- Three lanes still wrote while this was made, and their tests are in no batch: `wip-speed-parity` (44), `wip-c-kernel` (18), `wip-fmt-settled` (11). Each needs a batch or a pull request when it is done.
- One test of a review came after its batch was joined: `keeps_a_carriage_return_that_a_script_sends` of `review-75-fixes` was not in `train-75` (#1056).
- Branches with `wip-` in the name were still written too. The proof holds for the commits in "Commits that were read".

## How the proof was made

1. For every branch, all tests, functions and added lines were taken from its difference to its merge base with `main`, and looked up in the trees of `main` and of all batches. The numbers in the tables are these. Merged history proves nothing here, because land-63 went into land-72 as one commit.
2. Then it was checked that the batch named in the table is the one that has the tests, not just any batch.
3. A test with the same name can have another body. The bodies were compared, and where they differ, the batch that set the present one was looked up.
4. The old test files of all branches whose tests are not all in the batches (159 files) were put beside the joined tree and run: of 570 tests, 257 passed as they are, 313 failed. Every failing file was read; the reasons are in the tables. Nine of them showed the gap of #769, two showed faults that are repaired here.
5. The test suite of the joined tree was run; see "Checks".
6. The four reports of the former checks (`leftover-*`) were used, and a part of what they say was checked again. Two claims were wrong: `fuzz-panics` was called solved, but a class name behind a broken `url(` still crashed `rasp fmt`; and the cached Terraform step of `leftover-shell-infra-c` was lost when the batches were joined.

In the tables, "in the batches" means: in one of `reviewed-71`, `reviewed-74`, `train-75`, `wip-joined`, a `land-*` or a `review-*` branch. A name that is the same proves that the test is there. That it passes is proven by the suite: for land-65 to land-74 at d454d69ed, for land-75 and all reviews in the trial merge under "Checks".

## Faults and fixes

1. The second half of #769: names that are not UTF-8 after a crash, a restart without a race, writers held back until a crashed run has ended, leftovers of tools ended and temporary folders removed at a signal, fixes counted once (92a28fbe0 to 33812e99f).
2. A class name behind a `url(` that cannot be read crashed `rasp fmt` (15228f5ca, test 5026dc7cc).
3. A cached lint step saw only files below the folder of `rasp.toml`, so a changed Terraform module beside it kept the old result (6e4802390, test ea4fe1635).
4. A crash in the Dart rules ended the whole run; now the file is named and the others are checked and fixed (0cfde07ad, with its test).
5. The build without the optional languages did not compile in the joined tree: `src/fmt/depth.rs` imported `LazyLock` only for JavaScript (5365b13c8). CI builds that way.
6. A page of the docs was not laid out as `rasp fmt` does it, which fails CI (d454d69ed).
7. Two tests were repaired: the one of clang-tidy (76a04d78a) and the samples for Java in the table of false claims (8045835ca); see "Every test that failed". `reviewed-74` holds numbers 5 and 6 and the samples for Java too by now.

Repaired here and by the other session at the same time, and its version taken: two functions about signals that nothing called on macOS, which stops clippy there; chains of 20,000 parts, which the joined tree refused although land-72 lints them; backquotes around a here-string in `rasp lint --fix`, a rule name after an ignore comment that touches the next one, the silent plain text search of `rasp i18n` in scripts that are too deep, the folder of a report that an ended MCP server left behind, a lint-staged config whose name is quoted, a deep `biome.json` without a reason, scripts that lint and `rasp i18n` stopped at 1,000 levels instead of 20,000, a count of 3 fixes that a test took for 2, and a deep `tsconfig.json` that took time in the square of its depth (30,000 levels 3.1 s, 100,000 levels 42 s to over 80 s before; now it has the limit of the other configs).

## Choices

- A chain of calls with an empty comment: a test on `main` said that the comment may go, land-72 says that it is kept. Kept, because it loses nothing; the test `an_empty_comment_in_a_chain_may_go` of `crates/rasp-rustfmt` became `a_comment_in_a_chain_is_kept_whether_it_says_something_or_not`.
- `tests/ktlint_internal_error.rs` (2 tests) is not on this branch. It starts a fake ktlint process; land-72 deleted it in 769de22ea when ktlint was built in, and the join had brought it back. `a_fix_of_ktlint_counts_what_it_corrected` used a fake ktlint too and now asks the built-in one.
- Tests of several batches asked for opposite things. Each now asks for what the later batch decided on purpose.
- The brief gives the clippy command without exceptions. The vendored `rasp-oxc-*` and `rasp-oxlint` crates have test code that does not compile with all targets, on `main` as well. As in CI, they were left out of the workspace run and checked without their tests.

## Checks

All in this container (Linux), toolchain 1.100.1, at d454d69ed, the state before the last merge; what ran on the delivered commit is under "Unfinished". Only the whole suite and the count of instructions ran two commits earlier, at 8045835ca; after it came one removed line that lets the build without optional languages compile, and the layout of one page of the docs.

| Check | Result |
| --- | --- |
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets --locked --exclude 'rasp-oxc-*' --exclude rasp-oxlint -- -D warnings` | clean |
| `cargo clippy --locked -p 'rasp-oxc-*' -p rasp-oxlint -- -D warnings` | clean |
| Windows and macOS | `scripts/clippy-elsewhere.py`: clippy for `x86_64-pc-windows-msvc` and `aarch64-apple-darwin` with a stand-in for the C compiler, clean. A plain `cargo check` for Windows needs the C headers of Windows, which are not here |
| Whole suite, `cargo nextest run --workspace` with the excludes of CI | 10,771 tests: 10,770 passed, 1 failed, and that one cannot pass in this container (see below) |
| Tests that take a permission away, as a user that is not root | 39 test files, 1301 tests, all pass, `honest_files` with its 28 among them (run at c30aaada0) |
| New and changed tests beside 6 busy loops on 4 cores | 11 rounds of 111 tests, all pass; the other 19 rounds are missing |
| `cargo nextest run --locked --no-default-features --bin rasp --profile parts` | 1,260 passed. Before the repair (number 5) it did not compile |
| `rasp-oxc-css-parser`, `rasp-oxc-formatter-markdown`, doc tests | 8 passed; 74 passed; doc tests passed |
| `rasp --deny-warnings` and `rasp fmt --check` on the project itself, as in CI | no problems. The second found one page that was not formatted (number 6) |
| Python tests of CI: `eval`, `test_test_parts.py`, `test_clippy_elsewhere.py` | 268 and both scripts passed |
| Instructions, `scripts/bench.py count --limit 3`, both sides built as in CI | no command above +0.5% (`start`), `deadcode js` -22.9%, `run warm` and `plan` -16.7%; size +0.1%. Compared with `wip-joined` at c174e91d5 |

### Every test that failed at some time, and why

- `the_installed_programs_name_the_same_options` (rasp-ci): fails here always. It asks the installed `dnf` for its options, and `dnf` of this container cannot start (`ImportError: cannot import name '_error' from partially initialized module 'libdnf'`). No change touches it.
- On the joined tree before the repairs, 23 more:
  - deep scripts stopped at 1,000 levels: `deadcode_nesting` (2), `fmt_nesting`, `hard_inputs`, `lint_nested_code`, `lint_threads`, `memory_limits`;
  - faults of the join, repaired in the code: `shell_parity` (here-string), two unit tests of `src/engine.rs` (ignore comments), `signals_heard`;
  - tests that asked for what another batch had changed on purpose: `odd_folders` and `unprepared_system` (fake Java formatter), `unparsed_rules` (`ktlint/` is no rule name), `loc_parity` (an unknown language is a warning), `refused_threads` (three commands answer without more threads now), `rustfmt_parity` (a helper was there twice), `an_empty_comment_in_a_chain_may_go`, the unit tests of `server_tags` (`<!---->` is an empty comment) and of `lint_cache` (a helper lacked inputs);
  - `rasp watch`, the move of the root: the helper of the test drops a summary that comes within 50 ms. The order in the test was changed, 120 runs under load passed;
  - `marks_that_never_close...` of `src/deadcode/js/blocks`: time that grows in a step when a deep text gets its own stack, not in the square. The other session changed the counting.
- On the newer joined tree: `deeply_nested_code_does_not_end_a_lint_run`, `what_a_smaller_stack_could_not_check_is_never_passed_or_cached`, `a_fix_of_ktlint_counts_what_it_corrected`, `patterns_that_are_too_deep_are_named_and_the_rest_is_linted`, `a_deep_script_does_not_end_the_check_of_the_others`: two answers to the same limit, one of each session. The answer of the other session makes all of them pass.
- `a_part_that_does_not_compile_alone_is_checked_once` (`cfamily_lint_parity`): 37 of 600 runs under load. The test kept the cache inside of the project; the folder of the cache appears during the first run, so the project has changed while clang-tidy ran and its result is not stored. The test keeps its cache outside now: 2,000 of 2,000 passed. In use this costs nothing but one more run of clang-tidy.
- `an_answer_comes_once_its_thread_has_ended` (`fmt::mdx`): stopped for ever. A thread that crashed waited inside of the panic hook and held its lock. Both sessions repaired it in the same way.
- `no_cell_of_the_table_is_falsely_clean` and `a_report_of_pmd_without_files_is_told`: they fed a fake checkstyle and pmd, which are built in now. The samples got rules that still need the official programs.
- `every_command_survives_every_hostile_tree` passes, but takes more than 6 minutes in a debug build: `rasp i18n check` reads a script of 200 MB there, 1.3 s per MB, in proportion to the size.

### land-75 joined with the rest

For the proof, `wip-joined` of 04:30 (dc3da03e0), the first state that holds land-75 and all reviews, was merged with this branch and the whole suite was run on it: **11,120 tests, 11,102 passed, 18 failed.** One is `dnf`. The other 17 fail because land-72 and land-75 meet, not because work is missing: land-75 took google-java-format and RuboCop as the formatter that has to be started or downloaded in its tests, and land-72 built the first one in (the second came with Ruby):

- `tool_downloads` (7), `shared_format_runs` (2), `tool_failures`, `unprepared_system`, `fmt_second_run`, `fmt_stable`, `fmt_stuck_file`, `missing_tools`, `honest_lint`, `lint_fix_switches` (1 each).

The other session repairs them while this is written. On `wip-joined` at 57a6f42d2 these 17 tests and the others of `tool_downloads`, `tool_failures`, `shared_format_runs` and `unprepared_system` were run once more. Six still fail there: `a_comment_in_another_config_formats_the_files_again`, `the_last_of_fix_and_no_fix_counts`, `a_file_that_ends_its_formatter_costs_only_itself`, `many_files_share_the_runs_of_a_formatter`, and two that passed before: `a_relative_tools_folder_works_for_files_in_subfolders` and `a_temporary_folder_that_cannot_be_used_stops_nothing`.

That state is not in this branch, because it was not finished: this branch stays on the state that passed. Two findings of clippy in the joined tree (at 458d15072) that the next session needs:

- `crates/rasp-oxc-formatter-yaml/src/yaml_parser/mod.rs`: land-75 makes the module public, another batch exports `Scanner` from it, and clippy asks for an `# Errors` section. `pub(crate) use scanner::{Scanner, leading_spaces};` is enough; checked here.
- `src/deadcode/js/mod.rs`: `named` near line 3110 and `names` further down are too similar (`similar_names`, 7 places). One of them needs another name.

### Do the new tests fail without their repairs?

The new tests of this branch were put on `wip-joined` at 57a6f42d2, which has none of the repairs. 10 of 12 fail there. The two that pass: `a_crash_while_ruff_starts_on_other_files_never_ends_the_run` looks for a race and fails only now and then without the repair; `a_named_file_that_crashed_is_not_said_to_be_left_out_by_settings` guards what was right already.

## What could not be tried

- macOS and Windows: only checked by clippy, no test ran there.
- #1043: read, not built and not run.
- The reviews that came after `wip-joined` of 04:30: compared by name, not run here.
- The old test files inside crates (Kotlin, infra, Java, `rasp-write`) were compared by name and body, and not run in their old form.

## Commits that were read

| Branch | Commit |
| --- | --- |
| `main` | 4678f0d3a |
| `reviewed-71` | f07714d65 |
| `reviewed-74` | 421eadd10 |
| `train-75` | cf042c9e0 |
| `wip-joined` | d14d52fa4 |
| `land-71` | 4b4961e7f |
| `wip-land-65` | 6948250fe |
| `wip-land-72` | 1b0196d0e |
| `wip-land-73` | 11faadfda |
| `wip-land-74` | bc033bb96 |
| `wip-land-75` | 330b803ef |
| `leftover-formatters` | 4953fef39 |
| `wip-speed-parity` | 5fe05174c |
| `wip-c-kernel` | 16ffa7fbd |
| `wip-fmt-settled` | d48c4e3e1 |

## Table 1: every open pull request

| Pull request | Branch | Batch | Proof | Can go |
| --- | --- | --- | --- | --- |
| #1057 | `reviewed-74` | itself (#1057) | 1444 tests: 1442 in the batches, 2 on main; 11069 functions, all there. reviewed-71 with land-72, 73 and 74 and the reviews of land-72 and 74 | `reviewed-74` once it is on main |
| #1056 | `train-75` | itself (#1056) | 174 tests: 173 in the batches, 1 on main; 1342 functions, all there. land-75 on top of train-70 | `train-75` once it is on main |
| #1055 | `reviewed-71` | itself (#1055) | 420 tests: 285 in the batches, 135 on main; 2272 functions, all there. land-65, 70 and 71 with their reviews | `reviewed-71` once it is on main |
| #1050 | `never-falsely-clean` | land-74, in reviewed-74 (#1057) | 18 tests: 18 in the batches; 143 functions, all there. Its own pull request #1050, merged into wip-land-74. `google_java_format_that_prints_something_is_told` and `ktlint_that_fails_with_an_empty_report_is_told` are not in wip-joined and wip-reviewed-74: both start a process of a formatter that land-72 built in, so nobody needs them. Two more tests fed a fake checkstyle and pmd, which are built in too; repaired on open-pr-proof with rules that still need these programs | `never-falsely-clean` once #1057 is on main |
| #1047 | `docs-match` | land-75, in train-75 (#1056) | 278 tests: 10 in the batches, 268 on main; 848 functions, all there. All 10 tests that main lacks are in wip-land-75 and train-75 | `docs-match` once #1056 is on main |
| #1044 | `infra-rest` | land-75, in train-75 (#1056) | 77 tests: 76 in the batches, 1 on main; 560 functions, all there. All 76 tests that main lacks are in wip-land-75 and train-75 | `infra-rest` once #1056 is on main |
| #1043 | `leftover-formatters` | none: its own pull request #1043, MUST LAND | 519 tests: 23 in the batches, 496 under no such name; 1656 functions, 1228 under no such name. Finished, with its own pull request #1043. 496 of its tests with their fixes are in no batch and not on main; among them is all that was worth keeping of 8 old formatter branches. **It must be merged on its own**; see the finish line | not before it has a batch and that is on main |
| #1042 | `huge-projects` | land-74, in reviewed-74 (#1057) | 10 tests: 10 in the batches; 47 functions, all there. All 10 tests are in wip-land-74 and wip-reviewed-74 | `huge-projects` once #1057 is on main |
| #1040 | `shell-native` | land-75, in train-75 (#1056) | 19 tests: 19 in the batches; 600 functions, all there. All tests and functions are in land-75 | `shell-native` once #1056 is on main |
| #1039 | `fuzz-all` | land-74, in reviewed-74 (#1057) | 12 tests: 12 in the batches; 63 functions, 2 under no such name. `refuse_texts_with` became `leave_files_with`. Two new readers of land-68 went around its limit for deep configs; repaired on open-pr-proof | `fuzz-all` once #1057 is on main |
| #1038 | `upgrade-path` | land-75, in train-75 (#1056) | 7 tests: 7 in the batches; 13 functions, all there. All 7 tests are in wip-land-75 and train-75 | `upgrade-path` once #1056 is on main |
| #1037 | `release-notes` | none: texts only | no code. Texts for the release (`CHANGELOG`, release page). In no batch, it has its own pull request #1037 | not yet |
| #1036 | `i18n-schema-env-far` | land-74, in reviewed-74 (#1057) | 69 tests: 48 in the batches, 21 on main; 277 functions, all there | `i18n-schema-env-far` once #1057 is on main |
| #1035 | `embedded-scripts` | land-75, in train-75 (#1056) | 46 tests: 46 in the batches; 196 functions, all there. All 46 tests and 196 functions are in wip-land-75 and train-75 | `embedded-scripts` once #1056 is on main |
| #1031 | `any-system` | land-74, in reviewed-74 (#1057) | 16 tests: 16 in the batches; 44 functions, all there | `any-system` once #1057 is on main |
| #1030 | `migrate-far` | land-74, in reviewed-74 (#1057) | 51 tests: 30 in the batches, 21 on main; 186 functions, 1 under no such name. `refuse_unknown_source` became the check around line 998 of `src/i18n/check.rs`, which refuses with the same message (`source` in [i18n] is xx, which no locale file has) and exit code 2 | `migrate-far` once #1057 is on main |
| #1029 | `leftover-shell-infra-c` | land-71, in reviewed-71 (#1055) | 27 tests: 27 in the batches; 94 functions, all there | `leftover-shell-infra-c` once #1055 is on main |
| #1028 | `rust-lint-far` | land-71, in reviewed-71 (#1055) | 13 tests: 13 in the batches; 36 functions, all there | `rust-lint-far` once #1055 is on main |
| #1027 | `rare-failures` | land-65, in reviewed-71 (#1055) | 0 tests: adds none; 1 functions, all there. Changes 6 test files; every added line is in land-65 | `rare-failures` once #1055 is on main |
| #1025 | `leftover-ruby-dart-rust-go` | land-71, in reviewed-71 (#1055) | 76 tests: 75 in the batches, 1 on main; 1127 functions, all there | `leftover-ruby-dart-rust-go` once #1055 is on main |
| #1024 | `true-known-failures` | land-73, in reviewed-74 (#1057) | 7 tests: 7 in the batches; 12 functions, all there | `true-known-failures` once #1057 is on main |
| #1023 | `java-wide` | land-72, in reviewed-74 (#1057) | 908 tests: 906 in the batches, 2 on main; 8825 functions, 3 under no such name. The 3 names were replaced later: `line_length_until` by `Layout::exceeds_with`, which measures a long line in linear time (189466268), `find_member` by the table `Members` in `backing_property_naming.rs` (1221656b1), `JavaSetup` by `Setup` and `Lane`, one for Java and one for Kotlin (3bc77b076) | `java-wide` once #1057 is on main |
| #1012 | `kotlin-wide` | land-72, in reviewed-74 (#1057) | 914 tests: 912 in the batches, 2 on main; 8858 functions, 2 under no such name. The 2 names were replaced later: `ends_in_break` by `leaves`, which follows what ends an endless loop (16e114888), `test_name` by `plain_words` and `strict_method` (a612bd770) | `kotlin-wide` once #1057 is on main |
| #1009 | `cache-honest` | land-65, in reviewed-71 (#1055) | 1535 tests: 44 in the batches, 1491 on main; 4759 functions, 1 under no such name. `is_running` was written anew in `src/daemon` by land-65; its tests pass | `cache-honest` once #1055 is on main |
| #989 | `watch-late-events` | land-65, in reviewed-71 (#1055) | 24 tests: 24 in the batches; 145 functions, 12 under no such name. 12 helpers (`Doubts`, `passed_by`, ..) became `doubt_what_moved`, `doubt_what_was_glimpsed` and `limit_looks_again`; all 24 tests are there | `watch-late-events` once #1055 is on main |
| #988 | `watch-wake-ups` | land-65, in reviewed-71 (#1055) | 19 tests: 19 in the batches; 93 functions, all there | `watch-wake-ups` once #1055 is on main |
| #987 | `refused-resources` | land-65, in reviewed-71 (#1055) | 15 tests: 11 in the batches, 4 on main; 85 functions, 2 under no such name. `walk_each` became `survey::files_below`, `spawn_heard` became `spawn(.., true)` in `src/hooks/run.rs` | `refused-resources` once #1055 is on main |
| #986 | `unread-configs` | land-65, in reviewed-71 (#1055) | 16 tests: 15 in the batches, 1 on main; 106 functions, all there | `unread-configs` once #1055 is on main |
| #770 | `kotlin-ready` | land-72, in reviewed-74 (#1057) | 173 tests: 164 in the batches, 3 on main, 6 under no such name; 2262 functions, 19 under no such name. Its 6 other tests and 17 functions feed a fake `java` or `ktlint`; both are built in now, so nothing starts them | `kotlin-ready` once #1057 is on main |
| #769 | `crash-proof-2` | land-72, in reviewed-74 (#1057), and open-pr-proof | 97 tests: 77 in the batches, 20 under no such name; 1091 functions, 49 under no such name. land-72 has the first half (up to 43a04a46f). The 11 later commits with 15 tests were in no batch; they are on open-pr-proof with their tests, 5 of the 15 under the name that land-72 gave them. Replaced: `undo_the_unfinished` by `undo_before_the_stop`, `watch_panics` by `listen_for_panics`, `save_unless_linked` by `update_unless_linked`, `end_the_children` by `end_all` and `end_the_tools` | `crash-proof-2` once #1057 and open-pr-proof are on main |
| #761 | `java-ready` | land-72, in reviewed-74 (#1057) | 165 tests: 164 in the batches, 1 under no such name; 4368 functions, 6 under no such name. `a_batched_kotlin_format_past_the_time_limit_fails_its_files`, `forced` and `FORCED_CHECK` need a ktlint process, which is gone; `block_text` was rewritten | `java-ready` once #1057 is on main |
| #756 | `settings-fixes-2` | land-72, in reviewed-74 (#1057) | 169 tests: 159 in the batches, 10 under no such name; 808 functions, 40 under no such name. The 10 other tests and `rubocop_args`, `own_options`, `lint_apart`, `files_named_by_options`, `format_group`, `Halving`, `utf8_locale`, `SWIFTLINT` guard command lines of RuboCop, ktlint, google-java-format and SwiftLint, which are built in now and never started. Its import of lint-staged was lost for a quoted config name when joined with migrate-far; repaired on open-pr-proof | `settings-fixes-2` once #1057 is on main |
| #750 | `infra-parked-2` | land-72, in reviewed-74 (#1057) | 70 tests: 65 in the batches, 5 under no such name; 161 functions, 15 under no such name. The bodies of its 5 other tests are in `lint_broken_workspaces` and `rust_unchecked` in the words of land-72 ("src/x.rs:2:5 has an error that stops it", exit 2). Replaced: `run_clippy`, `blamed`, `BuildError`, `killed_targets` by `src/tools/rust.rs` and its harness | `infra-parked-2` once #1057 is on main |
| #748 | `linear-time-2` | land-72, in reviewed-74 (#1057) | 206 tests: 194 in the batches, 1 on main, 11 under no such name; 941 functions, 27 under no such name. Its 7 other tests, run against the joined tree: a name that is not UTF-8 is skipped with a warning by formatters that are built in now, `--diff` of a changed file ends with 1. Replaced: `fits_another` by `stack::probe` and `left_beside`, `in_code_span` by `markdown_lines::code_spans`, `left_to_ruff` by the list of files left out, `has_readable_name` is not needed by built-in formatters | `linear-time-2` once #1057 is on main |
| #333 | `fix/skip-empty-go-modules` | none, its owner decides | -. Not looked at, as asked | its owner decides |

## Table 2: every other branch

| Pull request | Branch | Batch | Proof | Can go |
| --- | --- | --- | --- | --- |
|  | `ci-minutes` | land-74, in reviewed-74 (#1057) | 0 tests: adds none; 2 functions, all there. Workflows only: all 473 added lines are in land-74 | `ci-minutes` once #1057 is on main |
|  | `evidence-texts` | none: texts only | no code. Two text files about merged pull requests; whether they are published is a decision about texts, no code depends on it | not yet |
|  | `fix-808` | main | 5 tests: 4 on main, 1 under no such name; 9 functions, 1 under no such name. Its missing test, run on the 4 inputs: all come out as it asks | `fix-808` now |
|  | `fix-infra-parser-other-language` | main | 2 tests: 2 under no such name; 5 functions, 2 under no such name. Its 2 tests ask that `parser` in `overrides` cannot change the language of a file; Prettier does change it and main follows Prettier on purpose, so nobody needs it | `fix-infra-parser-other-language` now |
|  | `fmt-svelte-template-text` | main | 1 tests: 1 under no such name; 6 functions, 2 under no such name. Its test, run on the 16 inputs: all come out as it asks (main solved it in another way, `fmt_markup_template_lines`) | `fmt-svelte-template-text` now |
|  | `fuzz-formatters` | leftover-formatters (no batch) and main | 172 tests: 172 under no such name; 714 functions, 453 under no such name. The older state of wip-fuzz-formatters. A style sheet of nonsense (`{b:(;>>>{})}`) still loses signs here; leftover-formatters refuses it | `fuzz-formatters` once leftover-formatters is on main |
|  | `fuzz-panics` | leftover-formatters (no batch) and main | 18 tests: 18 under no such name; 47 functions, 37 under no such name. The crashes are gone, but one was left that the old report calls solved: a class name behind a broken `url(` still crashed `rasp fmt`. Repaired on open-pr-proof with a test. Not needed: comments in unions, where main prints what Prettier prints | `fuzz-panics` once open-pr-proof is on main |
|  | `land-71` | land-71, in reviewed-71 (#1055) | 134 tests: 133 in the batches, 1 on main; 1310 functions, all there | `land-71` once #1055 is on main |
|  | `land-75` | land-75, in train-75 (#1056) | 171 tests: 170 in the batches, 1 on main; 1336 functions, all there | `land-75` once #1056 is on main |
|  | `port-kotlin-ready` | land-72, in reviewed-74 (#1057) | 21 tests: 18 in the batches, 3 under no such name; 1796 functions, 13 under no such name. An ancestor of kotlin-ready; the same 3 tests | `port-kotlin-ready` once #1057 is on main |
|  | `review-65-fixes` | reviewed-71 (#1055) | 139 tests: 138 in the batches, 1 on main; 639 functions, all there. Repairs from the review of that batch, all taken | `review-65-fixes` once #1055 is on main |
|  | `review-67-fixes` | main (#1051) | 21 tests: 21 on main; 56 functions, all there. Repairs from the review of that batch, all taken | `review-67-fixes` now |
|  | `review-68-fixes` | main (#1046) | no code. Repairs from the review of that batch, all taken | `review-68-fixes` now |
|  | `review-71-fixes` | reviewed-71 (#1055) | 142 tests: 141 in the batches, 1 on main; 1341 functions, all there. Repairs from the review of that batch, all taken | `review-71-fixes` once #1055 is on main |
|  | `review-74-fixes` | reviewed-74 (#1057) | 158 tests: 158 in the batches; 558 functions, all there. Repairs from the review of that batch. 2 of its tests are in none of the branches that land: `ktlint_that_fails_with_an_empty_report_is_told`, `google_java_format_that_prints_something_is_told` | `review-74-fixes` once #1057 is on main |
|  | `review-75-fixes` | train-75 (#1056) | 189 tests: 188 in the batches, 1 on main; 1367 functions, all there. Repairs from the review of that batch. 18 of its tests are in none of the branches that land: `the_settings_that_name_the_shell_of_packages_are_followed`, `a_variable_that_is_set_to_test_is_no_finding`, `a_config_above_the_folder_of_the_settings_counts`, `a_comment_in_a_recipe_of_several_lines_needs_its_backslash`, `the_old_name_of_a_workspace_is_read_at_the_commit`, `a_cached_lint_step_sees_that_a_sparse_checkout_ended`, `a_folder_is_not_compared_with_itself`, `a_batch_command_after_another_one_is_left_alone`, `an_older_version_behind_a_link_is_compared`, `a_name_that_terraform_may_never_read_is_a_warning`, `a_pipeline_passes_without_shellcheck_and_asks_again_once_it_is_there`, `a_file_that_a_dependency_brings_now_is_not_deleted`, `a_backup_beside_a_module_does_not_turn_the_rules_off`, `keeps_a_carriage_return_that_a_script_sends`, `an_editorconfig_that_never_ends_is_not_read`, `a_change_that_only_the_rules_of_another_module_forbid_is_reported`, `a_note_about_the_syntax_hides_no_other_finding`, `a_file_name_in_a_warning_does_not_reach_the_terminal_raw` | `review-75-fixes` once #1056 is on main |
|  | `stack-68` | main (#1046) | 112 tests: 112 on main; 297 functions, all there. Followed by the merged train-68 | `stack-68` now |
|  | `svelte-template-block-comment` | main | 1 tests: 1 under no such name; 7 functions, 2 under no such name. Its test, run on the 9 inputs: all come out as it asks | `svelte-template-block-comment` now |
|  | `sweep-fmt` | land-73, in reviewed-74 (#1057) | 5 tests: 5 in the batches; 20 functions, all there | `sweep-fmt` once #1057 is on main |
|  | `sweep-slow` | land-73, in reviewed-74 (#1057) | 6 tests: 6 in the batches; 36 functions, all there | `sweep-slow` once #1057 is on main |
|  | `sweep-sorted` | land-73, in reviewed-74 (#1057) | 4 tests: 4 in the batches; 9 functions, all there | `sweep-sorted` once #1057 is on main |
|  | `sweep-stable` | land-73, in reviewed-74 (#1057) | 8 tests: 8 in the batches; 20 functions, all there. `java_never_leaves_out_why_a_rule_failed` starts a ktlint process, which is gone with land-72; the 7 others are there | `sweep-stable` once #1057 is on main |
|  | `train-29` | land-72, in reviewed-74 (#1057) | 850 tests: 848 in the batches, 1 on main, 1 under no such name; 8674 functions, 30 under no such name. `only_a_library_or_a_build_script_stops_other_crates` is decided by `tests/rust_unchecked.rs` now; the functions are those of infra-parked-2 and java-ready | `train-29` once #1057 is on main |
|  | `triage-new-g3` | leftover-formatters (no batch) and main | 119 tests: 100 on main, 19 under no such name; 352 functions, 41 under no such name. 100 of 119 tests are on main; the others ask for comments in unions that Prettier prints as main does now | `triage-new-g3` now |
|  | `triage-new-g3-10` | land-71, in reviewed-71 (#1055), and main | 455 tests: 6 in the batches, 428 on main, 21 under no such name; 1498 functions, 77 under no such name. 428 of 455 tests are on main. Names with a line break or a colon and `SHELLCHECK_OPTS` came with land-71; the others start fake tools or ask for exit codes that main made stricter | `triage-new-g3-10` once #1055 is on main |
|  | `triage-new-g4` | leftover-formatters (no batch) and main | 95 tests: 52 on main, 43 under no such name; 262 functions, 83 under no such name. Brought to leftover-formatters (MDX, Terraform layout, `@ts-ignore`, media ranges); one test asks for the wording of a message | `triage-new-g4` once leftover-formatters is on main |
|  | `triage-new-g4-2` | leftover-formatters (no batch) and main | 156 tests: 119 on main, 37 under no such name; 549 functions, 66 under no such name. As triage-new-g4; `a_report_file_names..` asks for what main refuses on purpose | `triage-new-g4-2` once leftover-formatters is on main |
|  | `wip-bench-weak-spots-g2` | main | 54 tests: 43 on main, 11 under no such name; 255 functions, 24 under no such name. The 11 other tests start a fake tflint or ask for the old Java cache; `lint_tree` became `src/survey.rs` | `wip-bench-weak-spots-g2` now |
|  | `wip-c-kernel` | none yet: a lane of today | 18 tests: 18 under no such name; 143 functions, 60 under no such name. Began while this was made and still writes; its 18 tests are in no batch yet | not yet |
|  | `wip-fmt-settled` | none yet: a lane of today | 286 tests: 13 in the batches, 261 on main, 12 under no such name; 868 functions, 18 under no such name. Its session still pushes; it needs a batch or a pull request when it is done | not yet |
|  | `wip-fuzz-formatters` | leftover-formatters (no batch) and main | 228 tests: 228 under no such name; 890 functions, 586 under no such name. Fuzz harness, its saved files and fixes: brought to leftover-formatters. Left out there: a weekly workflow, and cases where main prints what Prettier or buf print | `wip-fuzz-formatters` once leftover-formatters is on main |
|  | `wip-infra-parked-3` | leftover-formatters (no batch) and main | 77 tests: 53 in the batches, 1 on main, 23 under no such name; 177 functions, 43 under no such name. File names like options, SARIF regions and unreadable Ruff configs were brought to leftover-formatters; broken workspaces are those of infra-parked-2 in land-72 | `wip-infra-parked-3` once leftover-formatters is on main |
|  | `wip-infra-ready-2` | land-71 and land-75 (#1055 and #1056) | 254 tests: 68 in the batches, 169 on main, 17 under no such name; 2503 functions, 40 under no such name. Files outside of the folder and cached steps came with land-71 (one of them was lost when joined; repaired on open-pr-proof). `buf breaking`, the rules across Terraform modules and `scripts/terraform-cross.py` are in land-75 (infra-rest) | `wip-infra-ready-2` once #1055 and #1056 are on main |
|  | `wip-joined` | all of them | 1630 tests: 1628 in the batches, 2 on main; 12057 functions, all there. Another session joins all batches here; open-pr-proof contains it | `wip-joined` once all batches are on main |
|  | `wip-joined-65` | land-65, in reviewed-71 (#1055) | 130 tests: 129 in the batches, 1 on main; 623 functions, all there. A trial join of land-65; all its tests are in reviewed-71 | `wip-joined-65` once #1055 is on main |
|  | `wip-land-63` | land-72, in reviewed-74 (#1057) | 911 tests: 909 in the batches, 2 on main; 8833 functions, 5 under no such name. The 5 names are those of java-wide and kotlin-wide, replaced as said there | `wip-land-63` once #1057 is on main |
|  | `wip-land-65` | land-65, in reviewed-71 (#1055) | 130 tests: 129 in the batches, 1 on main; 622 functions, all there | `wip-land-65` once #1055 is on main |
|  | `wip-land-72` | land-72, in reviewed-74 (#1057) | 939 tests: 937 in the batches, 2 on main; 8951 functions, all there | `wip-land-72` once #1057 is on main |
|  | `wip-land-73` | land-73, in reviewed-74 (#1057) | 35 tests: 35 in the batches; 104 functions, all there | `wip-land-73` once #1057 is on main |
|  | `wip-land-74` | land-74, in reviewed-74 (#1057) | 142 tests: 142 in the batches; 534 functions, all there. `google_java_format_that_prints_something_is_told` and `ktlint_that_fails_with_an_empty_report_is_told` are not in wip-joined and wip-reviewed-74: both start a process of a formatter that land-72 built in, so nobody needs them | `wip-land-74` once #1057 is on main |
|  | `wip-land-75` | land-75, in train-75 (#1056) | 171 tests: 170 in the batches, 1 on main; 1336 functions, all there | `wip-land-75` once #1056 is on main |
|  | `wip-leftover-formatters` | none: its own pull request #1043, MUST LAND | 519 tests: 23 in the batches, 496 under no such name; 1656 functions, 1228 under no such name. Finished, with its own pull request #1043. 496 of its tests with their fixes are in no batch and not on main; among them is all that was worth keeping of 8 old formatter branches. **It must be merged on its own**; see the finish line | not before it has a batch and that is on main |
|  | `wip-markup-ready-2` | leftover-formatters (no batch) and main | 202 tests: 117 on main, 85 under no such name; 588 functions, 165 under no such name. 39 tests and their fixes were brought to leftover-formatters; the others ask for something that Prettier does not print | `wip-markup-ready-2` once leftover-formatters is on main |
|  | `wip-never-falsely-clean` | land-74, in reviewed-74 (#1057) | 18 tests: 18 in the batches; 143 functions, all there. Its own pull request #1050, merged into wip-land-74. `google_java_format_that_prints_something_is_told` and `ktlint_that_fails_with_an_empty_report_is_told` are not in wip-joined and wip-reviewed-74: both start a process of a formatter that land-72 built in, so nobody needs them. Two more tests fed a fake checkstyle and pmd, which are built in too; repaired on open-pr-proof with rules that still need these programs | `wip-never-falsely-clean` once #1057 is on main |
|  | `wip-open-pr-proof` | this branch | 1459 tests: 1442 in the batches, 2 on main, 15 under no such name; 11100 functions, 26 under no such name | `wip-open-pr-proof` once `open-pr-proof` is pushed |
|  | `wip-prettier-zero-2` | leftover-formatters (no batch) and main | 316 tests: 29 on main, 287 under no such name; 873 functions, 704 under no such name. 287 tests are not on main under their name: 170 were brought to leftover-formatters, 74 pass on main, 34 ask for a comment in another place than main and Prettier put it, the rest have new names there | `wip-prettier-zero-2` once leftover-formatters is on main |
|  | `wip-reconcile-3` | land-71, in reviewed-71 (#1055), and main | 13 tests: 11 on main, 2 under no such name; 34 functions, 7 under no such name. Its test is on main as `a_header_that_promises_c_shows_its_c_errors_when_c_includes_it` | `wip-reconcile-3` once #1055 is on main |
|  | `wip-release-notes` | none: texts only | no code. Texts for the release (`CHANGELOG`, release page). In no batch, it has its own pull request #1037 | not yet |
|  | `wip-review-65-fixes` | reviewed-71 (#1055) | 139 tests: 138 in the batches, 1 on main; 639 functions, all there. Repairs from the review of that batch, all taken | `wip-review-65-fixes` once #1055 is on main |
|  | `wip-review-67-fixes` | main (#1051) | 21 tests: 21 on main; 56 functions, all there. Repairs from the review of that batch, all taken | `wip-review-67-fixes` now |
|  | `wip-review-68-fixes` | main (#1046) | no code. Repairs from the review of that batch, all taken | `wip-review-68-fixes` now |
|  | `wip-review-71-fixes` | reviewed-71 (#1055) | 142 tests: 141 in the batches, 1 on main; 1341 functions, all there. Repairs from the review of that batch, all taken | `wip-review-71-fixes` once #1055 is on main |
|  | `wip-review-72-fixes` | reviewed-74 (#1057) | 967 tests: 965 in the batches, 2 on main; 8998 functions, all there. Repairs from the review of that batch, all taken | `wip-review-72-fixes` once #1057 is on main |
|  | `wip-review-74-fixes` | reviewed-74 (#1057) | 158 tests: 158 in the batches; 558 functions, all there. Repairs from the review of that batch. 2 of its tests are in none of the branches that land: `ktlint_that_fails_with_an_empty_report_is_told`, `google_java_format_that_prints_something_is_told`. They start a ktlint and a google-java-format process, which are gone; nobody needs them | `wip-review-74-fixes` once #1057 is on main |
|  | `wip-review-75-fixes` | train-75 (#1056) | 189 tests: 188 in the batches, 1 on main; 1367 functions, all there. Repairs from the review of that batch. 18 of its tests are in none of the branches that land: `the_settings_that_name_the_shell_of_packages_are_followed`, `a_variable_that_is_set_to_test_is_no_finding`, `a_config_above_the_folder_of_the_settings_counts`, `a_comment_in_a_recipe_of_several_lines_needs_its_backslash`, `the_old_name_of_a_workspace_is_read_at_the_commit`, `a_cached_lint_step_sees_that_a_sparse_checkout_ended`, `a_folder_is_not_compared_with_itself`, `a_batch_command_after_another_one_is_left_alone`, `an_older_version_behind_a_link_is_compared`, `a_name_that_terraform_may_never_read_is_a_warning`, `a_pipeline_passes_without_shellcheck_and_asks_again_once_it_is_there`, `a_file_that_a_dependency_brings_now_is_not_deleted`, `a_backup_beside_a_module_does_not_turn_the_rules_off`, `keeps_a_carriage_return_that_a_script_sends`, `an_editorconfig_that_never_ends_is_not_read`, `a_change_that_only_the_rules_of_another_module_forbid_is_reported`, `a_note_about_the_syntax_hides_no_other_finding`, `a_file_name_in_a_warning_does_not_reach_the_terminal_raw` | `wip-review-75-fixes` once #1056 is on main |
|  | `wip-reviewed-71` | itself (#1055) | 287 tests: 285 in the batches, 2 on main; 1956 functions, all there. land-65, 70 and 71 with their reviews | `wip-reviewed-71` once it is on main |
|  | `wip-reviewed-74` | itself (#1057) | 1444 tests: 1442 in the batches, 2 on main; 11069 functions, all there. reviewed-71 with land-72, 73 and 74 and the reviews of land-72 and 74 | `wip-reviewed-74` once it is on main |
|  | `wip-shell-ready-2` | land-75 and land-71 (#1056 and #1055) | 101 tests: 43 in the batches, 58 under no such name; 1960 functions, 687 under no such name. The safety of `lint --fix` came with land-71, shfmt with land-75 (shell-native), scripts inside other files with land-75 (embedded-scripts). Not brought on purpose by those lanes: ShellCheck built in | `wip-shell-ready-2` once #1055 and #1056 are on main |
|  | `wip-speed-parity` | none yet: a lane of today | 45 tests: 1 on main, 44 under no such name; 216 functions, 130 under no such name. Its session still pushes; it needs a batch or a pull request when it is done | not yet |
|  | `wip-steady-tests` | main (#1034) | 0 tests: adds none; 1 functions, all there. Both tests are on main | `wip-steady-tests` now |
|  | `wip-sweep-sorted` | land-73, in reviewed-74 (#1057) | 4 tests: 4 in the batches; 9 functions, all there | `wip-sweep-sorted` once #1057 is on main |
|  | `wip-tools-batched` | main | 30 tests: 15 on main, 15 under no such name; 145 functions, 45 under no such name. The 15 other tests start fake versions of tools that are built in now | `wip-tools-batched` now |
|  | `wip-wide-crashes-g3` | main | 50 tests: 21 on main, 29 under no such name; 142 functions, 71 under no such name. No code left to bring: the heavy shell scripts are `tests/shellcheck_without_flow.rs`, the Java tests need a Java process, which is gone with land-72 | `wip-wide-crashes-g3` now |
|  | `wip-wide-tools` | land-71, in reviewed-71 (#1055), and main | 106 tests: 90 on main, 16 under no such name; 383 functions, 60 under no such name. The older state of wip-wide-tools-clang | `wip-wide-tools` once #1055 is on main |
|  | `wip-wide-tools-clang` | land-71, in reviewed-71 (#1055), and main | 148 tests: 132 on main, 16 under no such name; 489 functions, 50 under no such name. 132 of 148 tests are on main, the header warnings came with land-71; circles of imports are reported as buf reports them | `wip-wide-tools-clang` once #1055 is on main |
|  | `wip-wide-tools-g3` | land-71, in reviewed-71 (#1055), and main | 6 tests: 4 in the batches, 1 on main, 1 under no such name; 16 functions, 1 under no such name. All tests that main did not have came with land-71, except one about a missing CUDA, where main chose `cuda_files_get_no_error_when_cuda_is_missing` | `wip-wide-tools-g3` once #1055 is on main |
|  | `wip-wip-pr-fixes-2-g4` | leftover-formatters (no batch) and main | 56 tests: 51 on main, 5 under no such name; 157 functions, 18 under no such name. The ignore comment behind a statement was brought to leftover-formatters; two cases print what Prettier prints | `wip-wip-pr-fixes-2-g4` once leftover-formatters is on main |

The 10 branches `landnotes-*` hold one report file each and no code; the reports were read by the lanes that wrote them, and nobody needs them on main. All can go now: `landnotes-cache-honest`, `landnotes-java-wide`, `landnotes-kotlin-wide`, `landnotes-rare-failures`, `landnotes-refused-resources`, `landnotes-true-known-failures`, `landnotes-unread-configs`, `landnotes-watch-late-events`, `landnotes-watch-unseen-states`, `landnotes-watch-wake-ups`.

NOT FINISHED: the code is 21e46c4e0, see "Unfinished" for the checks that are missing.
