# Work report: shell scripts are formatted inside rasp (SHN)

Branch `shell-native`, from origin/main 0f7815811, merged with ca7944cbe.

## Finish line

| Requirement                                            | State                                                                                                               |
| ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------- |
| `.sh`, `.bash`, `.bats`, `.ksh` and mksh without shfmt | Reached. `tests/shell_built_in.rs` runs with an empty `PATH`, no network and an empty tools folder.                 |
| Files with a shell shebang                             | The shebang decides the dialect in the files that rasp formats today. See "Choices" for files without an extension. |
| Shell parts of other files that rasp formats today     | There are none: rasp formats shell only in files of its own.                                                        |
| At least 20,000 scripts of 60 projects equal to shfmt  | 31,527 scripts of 301 projects. 30,643 equal, 598 refused by both with the same message, the rest below.            |
| Left as it is and named, or the difference listed      | 100 left and named (they read their own lines), 167 not UTF-8, 19 differ because shfmt changes what they do.        |
| No script means anything else                          | Syntax trees compared for every file, and `bash --pretty-print` agrees on all files that bash accepts.              |
| A second run changes nothing                           | 0 of 30,662 formatted files change.                                                                                 |

`crates/rasp-shell/PARITY.md` has every number, with options, and every place where shfmt changes a script.

## Choices

- **Scripts without an extension stay unformatted.** The test `fmt_keeps_scripts_with_a_python_shebang_and_names_the_others` in `tests/lint_explicit_paths.rs` of main expects `failed bin/deploy  rasp has no formatter for it` for such a shell script. The brief says that tests of main stay as they are and that no feature is added, so rasp formats the same files as before. To change this, extend the three places in `src/fmt/mod.rs` that ask `ruby::is_script`.
- **A script that reads its own lines is left when those lines would change.** shfmt formats them. This is the only group of files where rasp does less than before. 100 of 31,527 files are left, 46 of them copies of `ltmain.sh`. With `--check` such a file fails the run, as every file that rasp leaves for a reason does.
- The cache keeps its old name `fmt-shfmt`, because a test of main checks it.
- `RASP_SHFMT` has no effect any more and is not mentioned anywhere.
- Tests of main that used a fake shfmt to test how rasp runs any external formatter now use google-java-format, ktlint or RuboCop. What they check is the same.
- `a_shfmt_that_stops_on_the_second_try_is_a_failure` in `tests/shell_parity.rs` is gone: it tested only how rasp called shfmt.

## Origin of the code

| Files                                                                              | Origin                                                  |
| ---------------------------------------------------------------------------------- | ------------------------------------------------------- |
| `lexer.rs`, `parser/`, `printer/`, `simplify.rs`, `token.rs`, `ast.rs`, `error.rs` | shfmt 3.15.0 (mvdan.cc/sh, BSD-3-Clause)                |
| `editorconfig.rs`, `pattern.rs`                                                    | mvdan.cc/editorconfig 0.3.0 (BSD-3-Clause)              |
| `tabwriter.rs`                                                                     | text/tabwriter of Go (BSD-3-Clause)                     |
| `signature.rs`, `walk.rs`, `self_read.rs`, `pos.rs`, `lang.rs`, `options.rs`       | written for rasp                                        |
| `tests/cases/*`                                                                    | written for rasp, expected text printed by shfmt 3.15.0 |

Nothing from ShellCheck was taken or read: `src/lint`, its tests and its recorded cases of the old branch are left out. The notices are in `packaging/licenses/components.toml`, `THIRD-PARTY-LICENSES.txt`, `THIRD-PARTY.md` and the site.

## Faults found and fixed

1. A google-java-format that ends without a word (killed, or an exit code alone) was reported as `failed A.java` with no reason. Now `killed by signal 9` or `exited with code 3 and printed no error`. Test: `a_formatter_that_ends_without_a_word_is_reported_with_the_reason`.
2. The cache of shell files did not notice a change of the user's own shfmt config (`~/.config/shfmt/editorconfig`). Test: `a_changed_user_config_formats_the_scripts_again`.
3. With `function_next_line` and `block_next_line` both set, the message was `the formatter printed nothing`. Now it names the two keys.

4. shfmt formats lines that a script reads from itself (help text, attached data). Now rasp keeps such a script. Tests: `leaves_a_script_whose_own_lines_it_reads`, `formats_a_script_that_reads_lines_that_stay_the_same`, `a_script_that_prints_its_own_lines_is_left_and_named`.
5. ktlint and google-java-format got their files through copies that up to 32 threads write at once. Where few files may be open, the whole batch failed with `Too many open files (os error 24)`, while the rest of rasp waits for a free one. main had this too, for shfmt as well. `Mirror` in `src/tools/mirror.rs` now waits like the rest. Test: `long_files_are_copied_for_a_formatter_when_few_files_may_be_open`, which failed 5 of 5 times without the fix.

## Checks

| Check                                                                           | Result                                                                                            |
| ------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| Corpus, every file, formatted until nothing changes, against shfmt 3.15.0       | 0 unexplained differences in 31,527 files                                                         |
| Every fourth file with 6 sets of options                                        | see PARITY.md                                                                                     |
| 3,665 inputs of shfmt's own tests with 21 sets of options                       | same messages, differences only where shfmt changes the code                                      |
| 62,000 randomly damaged pieces of the corpus as bash, bats, mksh and zsh        | no crash; every difference is one of the listed faults of shfmt, 4 more found                     |
| `bash --pretty-print` before and after                                          | 30,234 files, 47 printed another way, all read by hand and equal in meaning                       |
| 37 special cases, rasp of main with shfmt against this branch                   | 35 equal, 2 better (the message above, and `$` before backquotes)                                 |
| Nesting of 100,000 levels in 5 forms                                            | an error message, no overflow                                                                     |
| `cargo fmt --all --check`                                                       | clean                                                                                             |
| `cargo clippy --all-targets -- -D warnings`                                     | clean                                                                                             |
| `python3 scripts/clippy-elsewhere.py` (clippy for Windows and macOS)            | clean                                                                                             |
| All 722 test programs of the workspace                                          | pass, on the final code and with every official tool that CI installs except swift-format and dnf |
| Tests that take a permission away, as a user that is not root                   | pass: 15 test programs, `honest_files` with 26 tests                                              |
| Every new or moved test 30 times on busy cores                                  | 0 failures, after fault 5 was found this way and fixed                                            |
| `scripts/licenses.py --check`, `scripts/test_licenses.py`                       | pass                                                                                              |
| `scripts/bench.py count`, built as in the CI job, against ca7944cbe             | no command needs more: from -1.2% (`lint warm`) to +0.0%; `fmt cold` -0.0%, `fmt warm` -0.3%      |
| Program without the optional languages (`--no-default-features --bin rasp`)     | 1,114 tests pass                                                                                  |
| Doc tests, `eval` tests, `scripts/test_*.py` of the lint job, build of the site | pass                                                                                              |
| 28 parity suites, all languages, with the official tools of CI                  | pass                                                                                              |

The tests ran as CI runs them, without `rasp-oxc-*` and `rasp-oxlint`: the unit tests of these copies do not compile on main either (`insta` and `lazy_regex` are missing).

The size, the speed, the instruction count, the program without the optional languages and the doc tests were measured before the fix of fault 5. That fix is two wrapped calls in `src/tools/mirror.rs`, which shell formatting does not use. Clippy and all 722 test programs ran again after it.

## Tests that failed at some time, and why

- `tool_memory_budget`, `fmt_second_run`, `shared_format_runs`, `unprepared_system`: right after the change to other tools. They used shfmt in ways the new tool does not have (one file from stdin, a cached download, the text of a killed process). Fixed in the tests, except for the missing reason, which is fault 1 above.
- 12 `deadcode_*` suites, `fmt_js_unformatted`, `grep_parity`, `oxlint_parity`, `ruff_parity`: knip, Prettier 3.10.3, ripgrep, oxlint and ruff in the versions of CI were not installed. With them all pass.
- `few_open_files`, `every_program_starts_when_few_files_may_be_open`: once in 30 runs on busy cores. This was fault 5.
- `ruby_missing_plugin`: my own start script for RuboCop replaced the `GEM_PATH` that the tests set. Passes with the plain program, as in CI.
- `fmt_growth`: the disk of the container was full. Passes with space.
- As the user that is not root: `daemon` (could not write to `target/tmp`), 3 tests of `watch` (found no `cargo`), `sql_dialects` (stopped by my own limit of 400 seconds on an overloaded machine; passes as root in 623 seconds, and its two tests about permissions pass as that user).

## Size and speed

The release program grows from 116,132,120 to 116,442,712 bytes, which is 0.31 MB.

Middle of 7 to 60 runs in turn, 4 cores, one of them busy, cache off (`RASP_NO_CACHE=1`, because `--no-cache` of `rasp fmt` is only a flag for ruff), `shfmt -l` against `rasp fmt --check`:

| Files                                    | shfmt 3.15.0 | main with shfmt | this branch |
| ---------------------------------------- | -----------: | --------------: | ----------: |
| 5,000 scripts, already formatted (29 MB) |       1.44 s |          1.97 s |      0.57 s |
| 5,000 scripts, as in the projects        |       1.47 s |          3.18 s |      1.47 s |
| 16 KB, already formatted                 |       3.3 ms |          9.6 ms |      6.7 ms |
| 16 KB, not formatted                     |       3.6 ms |         15.2 ms |      9.5 ms |
| 455 KB, already formatted                |        32 ms |           41 ms |       35 ms |
| 455 KB, not formatted                    |        32 ms |           95 ms |       75 ms |

**The goal "faster than shfmt" is reached for 5,000 formatted files, equal for 5,000 files that change, and missed for one file.** This branch is faster than main in every row. What is left for one file:

- The start of rasp takes 2.5 to 3.4 ms (`rasp --version`), about as long as shfmt needs for the whole 16 KB file.
- A file that changes is parsed and printed a second time. That is what proves that its meaning is the same and that a second run changes nothing. shfmt does neither.
- For a file that changes, rasp also looks for signs of generated files (`src/keep`, a pattern that is compiled in every run) and counts the changed lines. In a profile of a 141 KB file these take about half of the instructions. Both serve every language and belong to other areas, so they are not touched here. The pattern in `src/keep/generated.rs` is the first place to look for whoever works there.

The time grows linearly with the size.

## What could not be tried

- Tests on macOS and Windows. Only clippy ran for both.
- mksh, ksh and Zsh are not in the container, so their scripts are compared by syntax tree and with shfmt, not by running a shell.
- `wip-shell-native` could not be deleted: the server answers 403 to `git push origin --delete` from this session. It holds an older copy of this branch and nothing else, so it can go.

FIX READY 9eb04eca528f4fe92ff1307fe92cd14032392b29
