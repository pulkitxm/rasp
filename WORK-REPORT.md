# reviewed-75: train-75, reviewed-74 and open-pr-proof in one branch

## What is in it

| Source | How |
| --- | --- |
| `reviewed-74` at 421eadd10 (main 4678f0d3a, land-63, 65, 71 to 74 and their reviews) | base |
| `train-75` at cf042c9e0 | merged, 31 files with conflicts |
| `open-pr-proof` at fb90fc22d | merged, conflicts in `src/tools/proto.rs` and the report |
| `review-75-fixes` after `cad5f03b2` up to 37ae6e549 | its 24 commits in their order; conflicts in `site/src/pages/docs/languages.astro` and `src/cli.rs` (`visible`, as its report asks) |
| `wip-reviewed-74` at 05d91b128 | the change to `src/deadcode/js/named_files.rs` with its test |
| `review-67-fixes` at 36be218fd | its last commit; the older ones are in the base, some in a later form |
| `review-68-fixes` at b1d71a4f4 | its last commit; the older ones are in the base |
| `review-71-fixes`, `review-74-fixes`, `train-74` | hold nothing new but reports |
| `java-last-line` at 9d43e62d7 | its five commits after 55eee1071, in `crates/rasp-java` and `eval/gate.toml` |
| `wip-joined` at a73c0d4a7 | not merged. It had joined the same batches, so its repairs of the tests that used a replaced program are taken, and three small repairs of code (below) |

`leftover-formatters`, `speed-parity`, `c-kernel` and `fmt-settled` are left for after the release, as asked.

## Both sides replaced programs

train-75 formats shell itself, reviewed-74 formats and lints Java and Kotlin itself. Together `rasp fmt` downloads nothing. The one program that it may start is an installed RuboCop. Linters are still downloaded: ShellCheck, mago, lychee, clang-tidy, and Checkstyle and PMD for settings that rasp does not have.

- Tests that used shfmt, google-java-format or ktlint as the program that is started, that is missing or that is downloaded use RuboCop, Checkstyle or ShellCheck now: `cache_honest/formatters`, `child_limits`, `fmt_cache`, `fmt_second_run`, `fmt_stuck_file`, `honest_formatters`, `lsp`, `missing_tools`, `refused_threads`, `shared_format_runs`, `tool_downloads`, `tool_failures`, `unprepared_system` and the table of `falsely_clean`.
- `scripts/hostile-run.py`: without a network `rasp fmt` has to pass now, and the case of a proxy that does not answer uses `rasp lint`, which needs ShellCheck.
- `src/tools/mirror.rs` copied files for programs that no longer exist, so it is removed with its three unit tests.
- `RASP_KTLINT`, `RASP_GOOGLE_JAVA_FORMAT` and `RASP_GOOGLE_JAVA_FORMAT_JAR` have no effect any more. rasp says so now, as it does for `RASP_SHFMT`; the test `a_variable_for_a_formatter_that_is_built_in_is_named` asks for it.
- The pages of the docs say the same.

## Faults of the join, repaired

1. `.github/workflows/twice.yml` would have run twice for each pull request, by itself and through `candidate.yml`. It keeps the form of reviewed-74, and the shell crate is in the path lists of `candidate.yml`.
2. The Terraform fix of train-75 stopped after its first round when a crash had restarted rasp, because reviewed-74 does not count a file twice. `write_fixes` returns how many files it wrote, and the fixes of several rounds are added up.
3. `rasp deadcode --production` forgot files that a config names when they look like tests (`src/deadcode/js/mod.rs`): reviewed-74 reads the workspaces in parallel and hid the outer set.
4. The key of a cached lint step took the older list of files.
5. A PHP file with a NUL byte: train-75 leaves it out, reviewed-74 lints it again on purpose (5647085de). The later decision holds, and `a_file_with_a_nul_byte_is_not_called_another_encoding` no longer names a PHP file.
6. The one sentence about how to leave a file out is in one constant for both sides.
7. From `wip-joined`: a program below the project is no script that may use a Terraform value, `sets_shellcheck` does not read a pipe, and the scanner of the YAML crate is not public.

## Tests by name

All tests of main, reviewed-74, train-75, open-pr-proof, all review branches and wip-joined were looked up. Compared with reviewed-74 these names are gone:

- `a_shfmt_that_stops_on_the_second_try_is_a_failure`, `a_batch_that_fails_is_split_until_the_file_is_found`: started shfmt.
- `common_dir_is_the_shared_parent`, `mirror_keeps_each_file_under_one_shared_directory`, `two_sources_never_share_a_mirrored_file`: the mirror folder.
- `fmt_names_the_formatter_that_could_not_be_installed` is `fmt_names_the_formatter_that_is_not_installed`, and `a_tool_that_must_be_downloaded_is_named_when_no_thread_can_look_for_its_host` is `a_download_is_named_when_no_thread_can_look_for_its_host`.

The 40 names that main and train-75 hold and reviewed-74 does not were explained by its report: land-72 removed them with the start of google-java-format and ktlint.

## Repairs of train-75 that had to survive

`src/fmt/settings_last.rs`, `src/cli/homes.rs`, `crates/rasp-write/src/leftover.rs`, `src/selection.rs`, `is_excluded_in_real_folder` in `src/lsp/worker.rs` and the refusal of a bare question mark as a type are there, each with its test.

## Checks

### Passed

- `cargo fmt --all --check`; clippy as in `ci.yml` for the workspace without the `rasp-oxc-*` crates and rasp-oxlint, with all targets, at the commit "Count the files of a lint run in one place and bring the pages up to date". The commits after it were compiled and tested, not linted.
- `cargo test --locked -p rasp-java` after the five commits of `java-last-line`: all 20 test programs, no failure.
- typos, `scripts/licenses.py --check`, `scripts/test_licenses.py`, `scripts/check-version.sh`, the 268 Python tests of `eval`, `test_test_parts.py`, `test_clippy_elsewhere.py`.
- `git merge-tree` with main 4678f0d3a: no conflict.
- The whole suite, `cargo nextest run --workspace --locked --exclude 'rasp-oxc-*' --exclude rasp-oxlint --profile parts`, with CI=true, GITHUB_ACTIONS=true, the parity tools and the managed tools, 11,147 tests, as root, on the state before the last seven commits: 11,142 passed, 4 failed (named below), and `tflint runs_the_rules_that_each_preset_selects` of rasp-infra was stopped by hand after 191 s without a result, because the session had to end: CI has to show whether it passes.

### Failed at some time, and why

- `honest_lint php_with_other_bytes_keeps_its_findings`: fault 5 above. Repaired (`Lint a PHP file that holds a NUL byte, as before the merge`). Not run again yet.
- `unprepared_system a_temporary_folder_that_cannot_be_used_stops_nothing`: the stand-in for Checkstyle, taken from `wip-joined`, printed its report in one line. It prints the lines of reviewed-74 again. Not run again yet.
- `swift_parity fmt_matches_swift_format` and `fmt_matches_swift_format_on_every_example`: swift-format was not installed in this container, because its installation takes it from a Docker image and Docker did not run yet. No fault of the branch. It is installed now. Not run again yet.

### Did not run

Left to CI, because the session had to end:

- clippy for the `rasp-oxc-*` crates and rasp-oxlint, `scripts/clippy-elsewhere.py` (Windows and macOS), and clippy on the last commit.
- `cargo nextest run --locked --no-default-features --bin rasp --profile parts`.
- `fuzz_fmt` with PROPTEST_CASES=400 (it ran in the suite with its usual number of cases).
- `scripts/bench.py count` against main. The numbers of this join are unknown.
- `scripts/hostile-run.py`: changed, never started.
- The build of the site and its tests; `rasp fmt --check` and `rasp check` on the repository with this build.
- The tests that take a permission away, as a user that is not root.
- The Ruby suites with the older RuboCop, the vendored CSS and Markdown parsers, and everything on Windows and macOS.
