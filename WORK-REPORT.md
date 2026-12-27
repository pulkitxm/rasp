# Batch land-70: check, Dart, Windows, and what older branches held (L70)

This branch joins four finished branches on `main` and repairs five more points. The session that lands it takes this file out again.

## What went in

| Branch                         | Commit    | Report read                                         |
| ------------------------------ | --------- | --------------------------------------------------- |
| check-far                      | 4f224ee95 | `REPORT.md` on that branch (seven faults)           |
| dart-far                       | 8fdda4d76 | `FIXES.md` on landnotes-dart-far (seven faults)     |
| windows-here                   | 927c3a5e1 | `FIXES.md` on landnotes-windows-here (eight faults) |
| leftover-safety-audit-deadcode | 1dcebe4c9 | `REPORT.md` on that branch (17 faults)              |

The four merges had no conflict. The commits named above come before the commits that put a report into `REPORT.md`, so that file is the one of `main`, byte for byte.

Then one commit for each point:

| Point                                                             | Commit    |
| ----------------------------------------------------------------- | --------- |
| A file that is not UTF-8 text and that nobody checked             | 5cb2c4258 |
| An error of a compiler or a parser that a rule turned off         | c75304cc8 |
| `check-added-large-files` after a move from pre-commit            | f08400c2e |
| Tests that send a signal the shell ignores                        | 040ec57d3 |
| Found by the review: JSON without a value, doubled braces in TOML | 9ef922302 |

Tests that the full run found after that were set right in commits of their own: 2b1a20509 for point 1, 1a7b91241 for point 2, 409f42e85 and 7b2f3fa4d for point 4.

A template with 40 open brackets needs no commit here, see point 5 below.

## The five points

1. **A file in Latin-1 that nobody checked counted as clean.** `rasp lint a.sql` said that no file was checked and ended with 0. Every language was tried in Latin-1 and in UTF-16. Swift, Markdown, MDX, and Dart without an SDK did the same as SQL; all other languages report a finding or end with 2 already. All of them now name the file ("cannot check a.sql: it is not UTF-8 text") and end with 2, with and without `--fix`, and the JSON says `"complete": false`. A tool that is `"off"` as a whole still ends with 0.
   `rasp check` stays as it was for SQL and the rest: its rules do run on such a text (the test puts conflict markers into 34 kinds of files in Latin-1, and each is found), so "checked 1 file" is true, and the guide says so. JSON and TOML were the exception: `json-syntax` and `toml-syntax` said nothing although such a file does not parse. They report it now.
   `rasp fmt` without `--check` keeps its exit code 0 with a warning, as its guide says; `fmt --check` ended with 2 before.
   Tests: `tests/other_encoding.rs` (5), and stricter lines in `honest_lint::text_that_a_linter_cannot_decode_is_counted` and `sql_crash::a_sql_file_that_is_not_utf8_is_counted_as_skipped` (0 became 2, and the file has to be named).
2. **`"rustc/E0308" = "off"` made a crate that does not compile end with 0.** An error that stops rustc keeps its level now, whatever `[rules]` or an override say. The same held for `govet/compile`, `buf/COMPILE`, `tflint/error`, `ktlint/`, `mago/parse`, `rubocop/Lint/Syntax`, `shellcheck/SC1072`, `SC1073` and `swiftlint/syntax_error`, and it is repaired for them too. Lints of rustc that have the number of an error, such as `E0133` for `unsafe_op_in_unsafe_fn`, can still be turned off, because rustc goes on after them. `clang-diagnostic-error` can be turned off too: clang-tidy checks the rest of the file after such an error, and projects without a compile database need it.
   Tests: `tests/unparsed_rules.rs` (4).
3. **`check-added-large-files` let a PNG of 3 MB pass after `rasp config migrate` or `rasp hooks migrate`.** `max-file-size` skips known binary extensions, minified files and lock files, and it only warns, so even a text file of 3 MB did not stop the commit. The hook becomes `rasp check --deny-warnings --rule max-file-size {files}`, and `rasp check` with that rule named by `--rule` measures every file. Files that Git LFS keeps are left out, as pre-commit does. A plain `rasp check` measures what it measured before. Two differences stay and are in the docs: changed files are measured too, not only new ones, and the budget is 1 MiB (`max_bytes`), not 500 KB.
   Tests: three at the end of `tests/hooks_migrate_pre_commit.rs`.
4. **Tests that send SIGINT failed or hung when the shell ignores it.** rasp rightly keeps ignoring what its parent ignores (`nohup`, a job in the background). `tests/support/signals.rs` gives the children of a test the default action back. All tests that send INT, TERM, HUP or QUIT use it: `atomic_writes`, `audit_cleanup`, `audit_fix`, `audit_pages`, `child_limits`, `ci`, `few_open_files`, `file_changed_while_running`, `killed_runs`, `lint_shellcheck_batches`, `tool_downloads` and `watch`. Before, `killed_runs`, `few_open_files`, `atomic_writes` and `file_changed_while_running` failed and `child_limits` hung with these signals ignored; now all twelve pass that way. `hooks_git_states`, which came with #1017 and left its check out without a word in such a shell, uses the helper too, and so do three tests that end a child with TERM (`agents`, `child_ends_with_parent` and a unit test of `src/child`).
   Tests: `tests/signals_heard.rs` (2): one starts itself in a shell that ignores the four signals, the other fails when a test program sends a signal without the helper.
5. **A `css` template with 40 open brackets kept `rasp fmt` busy.** `crash-proof-2` (816fb4cf9, pull request 769) solves it with its own copy of the CSS parser. Tried with a build of that branch: 40 brackets in a `css` template take 15 ms, 200 take 52 ms (this branch: stopped after 40 s with 40 brackets, and the time doubles with each bracket). CSS files, `<style>` in Vue and `styled.div` templates with 20, 40, 200 and 5000 brackets end at once too. `wip-land-63` (c3f1cda25) holds that parser, file for file. Nothing was changed here.

`wip-never-falsely-clean` (13f17a119) was read first. It repairs other silent answers (named pipes, `required_version` of tflint, clang-tidy, PMD and others) and none of these points; both change neighbouring lines in `src/engine.rs` and `src/tools`.

## Faults that the review of the whole difference found

- **`rasp check` called an empty `appsettings.json`, `cspell.json` or another file that may hold comments valid.** check-far lets such files have comments, and the parser it uses says nothing when there is no value at all. `main` reported them. They are reported again.
- **A table in doubled braces passed as TOML.** check-far reads a file again without its `{{ }}` tags when it does not parse, so `serde = {{ version = "1" }}` counted as a template. A name and one `=` right after the braces is a table now and gives the error again; `{{ x == 1 }}` and `{{ $y = 2 }}` stay tags.
  Tests: `json_with_comments_that_holds_no_value_is_no_json` and `a_table_with_doubled_braces_is_no_tag_of_a_template` in `tests/native_rules.rs`.
- Read and left as it is: everything else in the difference, among it the new table of options in `src/hooks/arguments.rs`, `src/deadcode/js/named.rs`, `src/slash.rs`, the end words of here-documents and the larger stacks.

## `main` moved during the work

`main` went from 0f7815811 to ca7944cbe (#1017). Its content is that of `train-66` (f2135d968), file for file, so what the brief asks about train-66 is done in the merge commit cce56a833. Four files conflicted:

- `DIVERGENCES.md`: both sides describe notebooks for deptry. One text now, with the tests of both; the other new sections are all kept.
- `src/deadcode/mod.rs`: new functions of both sides at the same place, all kept.
- `src/deadcode/python/deps.rs`: both sides taught rasp the syntax of IPython. Kept from this branch: a notebook that does not parse is named and the run ends with 2, and the longer list of cells that are Python (`%%debug`, `%%ipytest`, `%%pypy`). Kept from `main`: `%%file x.py` and `%%writefile x.py` count as Python, and lines keep their numbers.
- `src/hooks/run.rs`: this branch fills in placeholders in one pass and leaves `${files}` of the shell alone; `main` splits a command whose files do not fit and passes names that are not Unicode. Splitting now works on the one-pass version. Neither side had a test for both together, so there is one: `a_long_list_is_split_and_what_the_shell_or_a_file_name_says_stays`. The tools of the project in `PATH` (this branch) and the script in a variable on Windows (`main`) are both there.

Beside the conflicts: `analyze` in `src/deadcode/python/mod.rs` had grown too long for clippy with both sides in it, so the part about `paths` is a function of its own.

## How the other batches fit

Each was merged into this branch in a scratch worktree at the commit named here, the newest at the end of the work, and the merge thrown away. What follows are all files with a conflict, and how both sides stay in force. The joined code was read, not built or tested.

**wip-land-67 (bcba41189)**

- `crates/rasp-write/src/workers.rs`: both give the threads 64 MiB. Keep the check of this branch, which wants room for four times the stacks (`SHARE_FOR_STACKS`), and drop the second constant.
- `src/migrate/eslint.rs`: use `crate::fmt::depth::json5` of 67 for the first try, and keep `without_comments` with YAML of this branch as the second.
- `src/pipeline/cache.rs`: keep the walk with `Entry` and `Kind` of 67, and `entries` and `folders` of this branch for the configs below.
- `src/pipeline/mod.rs`: the key of a step needs both, the configs below its folder (this branch) and what is around it (67). Chain the two.
- `site/src/data/guides/check.ts`, `site/src/pages/docs/pipelines.astro`: join the texts.
- No conflict, but the same thing twice: both refuse the name of an unknown hook in `src/hooks/run.rs`. 67 asks first and names the known hooks; the test in `tests/hooks_run_meaning.rs` passes with either, so the later check can go.

**land-62 (fb7d38d18)**

- `DIVERGENCES.md`, `src/agents/commands.rs`, `tests/agents.rs`: come from `main`, not from this branch. Join the two texts about `.swiftformat`, and keep both fields of the answer (`files_fixed` and the one for a dry run).
- `src/audit/mod.rs`: keep `refuse_lighthouse_options` first and then create the report folder, both before the audit starts.
- `src/env/mod.rs`: keep `discover(.., &mut warnings)` of this branch, which names each pattern that finds nothing, and drop the general warning of 62. For the example keep `is_there` of this branch; keep its message too, because `tests/env_files.rs` asks for it and take over the exception of 62: a name with one of `SKIPPED_SUFFIXES` that does not exist gets a warning and no error.

**land-68 (99254c32d; wip-land-68, 6c8c2a0dc, conflicts in the same files)**

- `src/audit/mod.rs`, `src/env/mod.rs`: the same as with land-62, but 68 does not have that exception.
- `src/deadcode/js/mod.rs`: 68 reads the list of tsconfigs once. Put `is_template` of this branch into the place that makes this list.
- `src/tools/shell.rs`: keep both modules. A script leaves the common run when `no_shell_script` gives a reason (68, it stays as it is and the reason is told) or when `may_start_with_a_dash` is true (this branch, it is formatted alone).

**land-69 (cbbf51764, the same commit as wip-land-69)**

- `crates/rasp-write/src/workers.rs`, `src/migrate/eslint.rs`: the same as with 67.
- `tests/ruby_fix_keeps_programs.rs`: two new tests at the same place, keep both.

**wip-land-63 (c3f1cda25)** was not asked for, but it holds the CSS parser of point 5. It conflicts in 11 files: `workers.rs`, `guides/lint.ts`, `src/cli.rs`, `src/deadcode/js/mod.rs`, `src/deadcode/js/named.rs`, `src/deadcode/python/deps.rs`, `src/hooks/migrate.rs`, `src/python.rs`, `src/ruff_excludes.rs`, `src/tools/lint_cache.rs` and `src/tools/rubocop.rs`. How to join them was not worked out.

## Guarantees of the four reports, and the tests that hold them

All of these tests are in this branch and pass.

| Report                                                                                                                 | Tests                                                                                                                                                                                                    |
| ---------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| check-far: private keys in base64 and with any name before them                                                        | `tests/check_private_keys.rs` (2)                                                                                                                                                                        |
| check-far: examples are no secrets, longer tokens are found, calls in comments, templates of TOML, JSON with comments  | `tests/native_rules.rs` (5 new ones)                                                                                                                                                                     |
| dart-far: 1, 5 and 6 (`this.` in an enum, `kDebugMode` through parts and exports, a severity under `linter: rules:`)   | `crates/rasp-dart/tests/fixes.rs`, `src/lint/libraries.rs` and `src/lint/settings.rs` of that crate                                                                                                      |
| dart-far: 2, 3, 4 and 7 (files without a package, good fixes that were taken back, a wrong warning, packages left out) | `tests/dart_parity.rs` (4 new ones)                                                                                                                                                                      |
| windows-here: 1 and 4 (code keeps its backslashes, names of files outside the folder)                                  | `src/slash.rs` (5 new ones), `tests/windows_paths.rs` (Windows only)                                                                                                                                     |
| windows-here: 2 and 3 (a path in another case, folders of Python tests)                                                | `src/canonical.rs`, `src/deadcode/python/mod.rs`, `tests/windows_paths.rs`                                                                                                                               |
| windows-here: 5 and 6 (too many files for a command, a folder too deep for a tool)                                     | `tests/hooks.rs`, `src/tools/managed.rs`                                                                                                                                                                 |
| windows-here: 7 and 8 (faults of tests)                                                                                | `null.ts` in five test files, `GODEBUG=goindex=0` in `tests/go_unchecked.rs`                                                                                                                             |
| leftover: here-documents, dead code, hooks, env                                                                        | `tests/fmt_here_document.rs`, `tests/deadcode_held_back.rs`, `tests/deadcode_read_in_full.rs`, `tests/hooks_run_meaning.rs`, `tests/hooks_migrate_meaning.rs`, `tests/hooks.rs`, `tests/env_files.rs`    |
| leftover: links, `.raspignore`, Ruby, audit, nested code, `.eslintrc`, submodules                                      | `tests/links_parity.rs`, `tests/raspignore_patterns.rs`, `tests/ruby_fix_keeps_programs.rs`, `tests/audit_pages.rs`, `tests/lint_nested_code.rs`, `tests/config_migrate.rs`, `tests/default_excludes.rs` |
| leftover: excludes and configs of nested folders, cached steps                                                         | `tests/per_file_config.rs` (4 new ones)                                                                                                                                                                  |

The names of all tests of `main` (11121), check-far (11002), dart-far (11001), windows-here (11046) and leftover-safety-audit-deadcode (11017) were compared with this branch: none is missing. One test is ignored that `main` does not have, the comparison with the official Lighthouse from the leftover branch, which is ignored there too. No assert was removed by this batch.

## Tests of `main` whose expectation changed, always to a stricter one

- `honest_lint::text_that_a_linter_cannot_decode_is_counted`, `sql_crash::a_sql_file_that_is_not_utf8_is_counted_as_skipped` and `missing_tools::a_file_that_is_no_text_is_named_as_such`: `rasp lint` ends with 2 where it ended with 0 (point 1).
- `lint_engine_failures::a_syntax_error_does_not_hide_that_the_other_packages_were_not_vetted`: with `"govet/compile" = "off"` the syntax error is still reported and the run ends with 1; it was 0 with no finding (point 2).
- `tests/hooks.rs`: what the leftover branch changed and explains in its report (`set -e` in a script that has several lines, lint-staged without a config).

## What was tested

All in a container with Linux, 4 cores and the tools of CI. Versions of the tools as in `.github/actions/parity-tools`.

| Check                                                                                                                             | Result                                                                                                                                                                                                                                                                      |
| --------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `cargo nextest run --workspace` as in CI, on the four merges alone                                                                | 9034 passed, 0 failed                                                                                                                                                                                                                                                       |
| The same with everything in this branch and `main` at ca7944cbe, in four parts                                                    | 9140 run, 9138 passed, 2 failed at first, see below; both pass now                                                                                                                                                                                                          |
| `cargo test --workspace --no-fail-fast`, in a shell that ignores INT, QUIT and HUP, as a job in the background under `nohup` does | exit code 0: 738 programs, 9140 passed, 0 failed, 14 ignored                                                                                                                                                                                                                |
| `cargo nextest run --locked --no-default-features --bin rasp`                                                                     | 1123 passed                                                                                                                                                                                                                                                                 |
| Doc tests; `fuzz_fmt` with 400 cases for each language                                                                            | pass                                                                                                                                                                                                                                                                        |
| `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and both clippy commands of CI                             | clean                                                                                                                                                                                                                                                                       |
| `scripts/clippy-elsewhere.py` (Windows with MSVC and macOS, all targets)                                                          | clean                                                                                                                                                                                                                                                                       |
| `scripts/bench.py count --limit 3` against `main`, set up as in CI                                                                | largest change +1.2% (`lint cold`), then +0.7% (`check cold`), all others 0.1% or less                                                                                                                                                                                      |
| Site build with Node 24                                                                                                           | 262 pages                                                                                                                                                                                                                                                                   |
| `rasp --deny-warnings` and `rasp fmt --check` on this repository                                                                  | clean                                                                                                                                                                                                                                                                       |
| Tests of `scripts/`, `eval/` and the app token action                                                                             | pass                                                                                                                                                                                                                                                                        |
| The four ignored tests of `audit_sites` and the five of `audit_cleanup` that need Chrome and Lighthouse and are ignored in CI     | pass with Chromium; the three new or changed ones are among the 30 rounds below                                                                                                                                                                                             |
| Every new or changed test 30 times on idle cores                                                                                  | all pass in every round                                                                                                                                                                                                                                                     |
| Every new or changed test 30 times on busy cores (beside the full run, load 10 to 30 on 4 cores)                                  | all pass in every round, but for the guard below; it passes 30 of 30 since its fix                                                                                                                                                                                          |
| As a user that is not root, on a copy that belongs to them                                                                        | `honest_files` 26 of 26, and all 29 other test programs that take a permission away, among them the unit tests of rasp (1309), `fmt_unchecked`, `hostile_trees`, `java_closed_files`, `lint_locked_folder`, `rust_unchecked`, `scoped_files`, `unchecked_files` and `watch` |

`cargo check --all-targets --target x86_64-pc-windows-msvc` alone stops in this container, because the C parts of three packages want a compiler for Windows. `scripts/clippy-elsewhere.py` brings a stand-in for it and checks the same code and more.

Red without the repair: the new tests of points 1 to 3 and of the review ran against a program with the four merges only, and each failed there. The tests of point 4 ran before and after with the signals ignored.

## Every test that failed, and why

- `missing_tools::a_file_that_is_no_text_is_named_as_such`: it wanted the old exit code 0 of `rasp lint` for a Dart file in Latin-1. That is the fault of point 1. It wants 2 now.
- `lint_engine_failures::a_syntax_error_does_not_hide_that_the_other_packages_were_not_vetted`: it wanted no finding with `"govet/compile" = "off"`. That is the fault of point 2. It wants the finding now.
- `signals_heard::every_test_program_that_sends_a_signal_can_do_so_in_the_background`: it did its work. `tests/hooks_git_states.rs` came with #1017 and sends signals; it left out its check without a word when the shell ignored them. It uses the helper now.
- `agents::a_cancelled_ci_call_leaves_no_task_running`, `child_ends_with_parent::a_rasp_started_by_rasp_ends_when_its_parent_is_killed` and the unit test `a_tree_ends_as_soon_as_its_last_process_does`: only in a shell that ignores TERM too, which no usual shell does. Their children end by TERM and inherited the ignoring. They use the helper now.
- `lsp` (three tests, then the run was stopped): only in that same shell. The language server ends its helper processes with TERM, and these go on when TERM is ignored from the start. With INT, QUIT and HUP ignored they pass. Nothing was changed: whoever starts rasp with TERM ignored asks for this.
- `daemon` (1) and `rust_unchecked` (1) as a user that is not root: my setup. A mount between two folders that the test renames across, and certificates that the user could not read. With both put right, 32 of 32 and 70 of 70.
- Three of the new tests on their first run, before they were committed: wrong expectations of mine (`a.sh` in Latin-1 is only a warning; a tool that is off as a whole; `RASP_DART=none`).
- `atomic_writes::a_kill_in_the_middle_of_a_write_keeps_the_original` under a wrapper in Python: Python ignores SIGXFSZ and hands that down. It passes with a wrapper in the shell.
- In CI's formatting check, `site/src/pages/docs/pipelines.astro` of the leftover branch was not formatted. It is now.

Repairs of the container, not of tests: `dnf` got a Python 3.12, `p7zip` was missing, and swift-format came from the toolchain of swift.org.

One clippy finding in a new test (`src/hooks/run.rs`) was repaired before the last runs.

## Not tested

- macOS and Windows at run time. `tests/windows_paths.rs` and the parts for Windows were only compiled here; windows-here ran them under Wine.
- The joined code of the trial merges with the other batches.

LAND READY 7b2f3fa4dcc8f7c85d8dd2063b68c888fc28d3a5 ca7944cbe4f393a94fe3f93e49071166b439d252
