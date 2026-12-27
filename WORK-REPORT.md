# A file that rasp could not check is never reported as clean (NFC)

## Result

The finish line is reached for the commands, engines and reasons in the table at the end, with the limits listed under "What the table does not show".

- `tests/never_falsely_clean.rs` goes through 12 commands (the 11 of the task; `audit web` has one row for the static part and one for the browser part), 277 rows of language and engine, and 27 reasons: 7479 cells. 4130 are tested, 3349 are marked as impossible with a reason.
- On `origin/main` as it was at `ca7944cbe`, 531 trials in 323 cells were wrong: exit code 0 without the name of the file or the tool, or no end at all (46 trials). One of the 323 was a mistake of the test itself (it did not accept "RuboCop" for "rubocop"), so 322 were faults. Now none is wrong.
- 17 faults are repaired, one commit each, each with a small test. All 17 small tests fail on `origin/main` (`6d9502287`) and pass on this branch.
- The whole table takes 40 to 59 seconds alone on 4 cores. The limit was 60, so there is little room left.
- `origin/main` moved to `6d9502287` at the end. It is merged, without conflicts, and all tests ran again on the result.

## Faults and fixes, in the order of the commits

| Commit | Fault on main | Fix |
|---|---|---|
| f3c78e6d8 | `check` and `spell` counted a skipped file ("Skipped 1 file: 1 contains a NUL byte") with exit code 0 and did not name it, in text and with `--format github` | The list that `--strict` prints is also printed when nothing else told of the file. Exit codes stay as they were |
| d04fb2995 | A source with a zero byte that rasp knows but does not format, such as a Dockerfile, counted as "binary" and was never named | It counts as a source that contains a NUL byte |
| 1c84204ba | `check`, `spell` and `lint` left out a file that was named on the command line, because of `files.exclude`, an ignore file, a default, or because it is outside a Go module or cargo package, and did not name it | `warning: FILE was not checked: REASON`. `lint` does not repeat it where the summary names the tool ("left out by RuboCop") |
| 3755c46cf | shellcheck ends with exit code 1 and an empty list of comments: "no problems" | Reported as a failure of shellcheck |
| d16e1d986 | mago ends with exit code 0 and prints nothing: "no problems" | Reported as a failure. Only its own message "No files found to lint" counts as left out by `mago.toml`, and that is shown |
| 4ca9a9ece | clang-tidy prints something that is no report, exit code 0: "no problems" | Reported as a failure. An empty output still means that all is well |
| 272aa684e | dart analyze prints garbage or half a line: "no problems" | Reported as a failure |
| ce6e4db05 | google-java-format prints something although it was asked to change the files in place: "formatted" | Every file of that call is reported with the line that was printed |
| 810af977f | ktlint fails with an empty report: "no problems" | Reported as a failure |
| 5be046774 | A file with a plain name that is missing in the report of checkstyle was taken for clean | rasp asks for every missing file, not only for names outside ASCII |
| 6c71fad89 | A report of pmd without `files` was taken for an empty one | It cannot be read |
| 7e9a231ca | A report of a tflint plugin without `issues` was taken for an empty one | It cannot be read |
| 8c6e98d4a | `required_version` in `.tflint.hcl` was ignored | A version that 0.66.0 does not meet is an error with file and line. This follows the setting of tflint as it is documented; the real tflint was not run to compare |
| bea767955 | Broken lines of a `.po` catalog were passed over | An error with the line |
| 15e9e5293 | The static audit passed over a page that is a link to nowhere or a named pipe | The page is listed as one that could not be audited, exit code 1 |
| 5a484b43f | `deadcode`, `i18n check`, `schema validate` and others waited forever for a named pipe | Walks pass over pipes. A pipe that is named is refused, as `check` did already |
| 11fed7414 | `ci` waited forever when a thread could not be started after its task had been started | The thread is started first, and a failure is the error of the task. Release builds stop with a crash there (`panic = "abort"`), so only other builds hung |

## Decisions

- An exit code other than 0 counts as "not clean", even when the message is poor. That is the finish line of the task.
- A formatter that changed the file has told of it.
- `lint` stays silent about the name of a file that the project's own RuboCop config leaves out. `ruby_unfollowed.rs` asks for that, and the summary names RuboCop.
- The first commit brings the helpers of the test file, and a later one uses all of them. `cargo clippy -D warnings` is clean on the whole branch; the commits between were not built one by one and have unused helpers.
- `audit web` needs Node.js and Chrome. The test uses `RASP_LIGHTHOUSE` with a stand-in, as `tests/audit.rs` does.
- `google-java-format`, `clang-tidy` and `dart analyze` print nothing when all is well. No output with exit code 0 can not be told from a good run, so "prints nothing" is not tried for these three. Garbage and half a result are tried.

## What the table does not show

- **Other formats.** Text runs every trial. JSON, SARIF and GitHub run the first way of each reason, and when a run does not name every file, only the first file of each engine is tried alone. Files that are too large are tried with one file for each engine. A fault that needs one certain language and one certain format together can be missed.
- **Formats that do not exist.** `deadcode` has no SARIF (codeclimate is tried instead), `audit` has no SARIF (markdown instead), `ci` has no GitHub report.
- **Syntax errors in external tools** are marked as "the tool reads the syntax". This was tried by hand, not by the test: the real shellcheck, checkstyle, pmd, ktlint, clang-tidy, mago, shfmt, google-java-format, go and cargo each got a broken file, and each time rasp named the file with exit code 1 or 2.
- **Stand-ins.** The tools are shell scripts. A new version of a real tool that prints something else is not covered.
- **Configs that a tool reads itself**, such as `.shellcheckrc`, `.editorconfig`, `.clang-tidy`, `lychee.toml` or `analysis_options.yaml`, are not broken in the test.
- **No thread and no memory** are tried on Linux only. macOS does not know `ulimit -v`.
- **Windows** has no such test (`cfg(unix)`): the stand-ins are shell scripts.
- **The daemon, `watch`, the editor server, the MCP server and Git hooks** are not in the table. The test runs with `RASP_NO_DAEMON=1`.
- **Read permission.** As root, the cells of "Unreadable" check nothing. They were run as another user, see below.

## Poor messages that are left

The exit code is right, but the message names neither file nor tool:

- `spell` with a broken `_typos.toml` prints only the TOML error.
- `lint` with a named `.js` file that is a link to nowhere prints "No files found to lint".
- `ci --report sarif=PATH` does not hold everything that the terminal shows for files with a zero byte.

## Checks

All on this branch with `origin/main` `6d9502287` merged, the newest commit when the last tests ran.

| Check | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `scripts/clippy-elsewhere.py` for Windows and macOS | clean |
| `cargo check --all-targets --target x86_64-pc-windows-msvc` | stops in the build script of `psm`, which needs a Microsoft compiler. The script above checks the same targets without one |
| `cargo test --workspace --no-fail-fast` | 9227 passed, 97 failed, 13 ignored. The same 97 fail on `ca7944cbe`, see below |
| The new test file, 30 times next to that run (load 36 to 69 on 4 cores) | 30 of 30 passed, 67 to 112 seconds each |
| As a user that is not root, in a copy of its own: the new test, `honest_files.rs`, the other test files that take a permission away, and the tests of `rasp-infra` and `rasp-write` | all passed |
| `scripts/bench.py count --limit 3` | between -0.1% and +0.2% for every command, size +0.03% |

The instructions were counted against `ca7944cbe`, before the merge and before the last change to `src/cli.rs` (three lines that run only when a file was left out). They were not counted again. `cargo check` for Windows was tried before the merge.


## Every test that ever failed

- 97 tests in 16 targets fail here and in the same way on plain `ca7944cbe`, in a second worktree on this machine. `knip`, `vulture` and `oxlint` are not installed (`deadcode_*`, `deadcode_parity`, `oxlint_parity`). The ripgrep, ruff and Prettier on this machine print something else than `grep_parity`, `ruff_parity` and `fmt_js_unformatted` (`only_a_blank_line_after_a_node_stays_a_blank_line`) expect.
- `ruby_unfollowed::ignoring_parents_counts_for_files_with_a_rubocop_config_only` failed because of my warning in `lint`. The warning was made smaller; the test was not touched.
- `audit_fix`, `fmt_java_batches`, `fmt_stuck_file`, `dart_limits`, `dart_projects`, `tool_failures` and `rust_parity` failed because of first versions of the fixes. The fixes were changed, not the tests.
- The new table failed once on `ci` with little memory. That was the last fault in the list, not chance.
- The new table failed after the merge of `6d9502287`: rasp now reports a clippy that compiled nothing, and the stand-in of cargo did not list what it had built. The stand-in was repaired. The change on main is right.
- The new table failed as a user that is not root, because the test wrote twice to a file that it had closed. The test was repaired.
- Three of the new small tests passed on `origin/main` at first, so they proved nothing. They were rewritten and fail there now.

## What could not be tried

- macOS and Windows: only clippy ran for them.
- The parity tests named above, for lack of the tools.
- `audit web` with a real browser.

## The table

`t` is tested. A number is the reason why the cell is impossible. A cell is tested when it is tried for a walk, for a named file, or for both. The test prints this table with `cargo test --test never_falsely_clean -- --nocapture`.

| Command, language, engine | NotInstalled | CannotStart | Fails | Killed | Hangs | NoResult | HalfAResult | LeavesOut | NoDownload | BrokenConfig | OtherVersion | Unreadable | Folder | BrokenLink | Pipe | Empty | NotUtf8 | Bom | Nul | TooLarge | Syntax | Changes | NoThread | NoOpenFile | NoMemory | BrokenCache | Ignored |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **check** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| Python, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JavaScript, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSX, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TypeScript, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TSX, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Vue, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Svelte, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Astro, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| HTML, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| CSS, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| SCSS, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Less, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSON, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSON with comments, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| YAML, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TOML, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Markdown, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| MDX, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| GraphQL, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| SQL, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Shell, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Dockerfile, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| GitHub workflow, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Go, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Rust, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Java, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Java, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Kotlin, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Swift, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| C, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| C++, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| PHP, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Ruby, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Dart, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Terraform, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Protocol Buffers, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| **check --rule secrets** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| Python, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JavaScript, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSX, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TypeScript, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TSX, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Vue, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Svelte, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Astro, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| HTML, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| CSS, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| SCSS, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Less, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSON, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSON with comments, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| YAML, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TOML, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Markdown, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| MDX, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| GraphQL, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| SQL, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Shell, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Dockerfile, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| GitHub workflow, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Go, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Rust, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Java, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Java, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Kotlin, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Swift, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| C, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| C++, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| PHP, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Ruby, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Dart, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Terraform, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Protocol Buffers, rules of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| **lint** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| Python, ruff | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| JavaScript, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSX, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TypeScript, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TSX, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Vue, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Svelte, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Astro, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Markdown, lychee | t | t | t | t | t | t | t | t | t | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 6 | t | t | t | t | t | t |
| MDX, lychee | t | t | t | t | t | t | t | t | t | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 6 | t | t | t | t | t | t |
| SQL, sqruff | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Shell, shellcheck | t | t | t | t | t | t | t | t | t | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 7 | t | t | t | t | t | t |
| Dockerfile, hadolint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| GitHub workflow, actionlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | 8 | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Go, go vet | t | t | t | t | 9 | t | t | t | t | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 7 | t | t | t | t | t | t |
| Rust, clippy | t | t | t | t | 9 | t | t | t | t | t | 2 | t | 8 | t | t | 3 | t | t | t | 5 | 7 | t | t | t | t | t | t |
| Java, checkstyle | t | t | t | t | t | t | t | t | t | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 7 | t | t | t | t | t | t |
| Java, pmd | t | t | t | t | t | t | t | t | t | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 7 | t | t | t | t | t | t |
| Kotlin, ktlint | t | t | t | t | t | t | t | t | t | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 7 | t | t | t | t | t | t |
| Swift, swiftlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| C, clang-tidy | t | t | t | t | t | t | t | t | t | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 7 | t | t | t | t | t | t |
| C++, clang-tidy | t | t | t | t | t | t | t | t | t | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 7 | t | t | t | t | t | t |
| PHP, mago | t | t | t | t | t | t | t | t | t | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 7 | t | t | t | t | t | t |
| Ruby, rubocop | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Dart, dart | t | t | t | t | t | t | t | t | t | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 7 | t | t | t | t | t | t |
| Terraform, tflint | t | t | t | t | t | t | t | t | t | t | t | t | t | t | t | 3 | t | t | t | 5 | 7 | t | t | t | t | t | t |
| Protocol Buffers, buf | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| **fmt** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| Python, ruff | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| JavaScript, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSX, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TypeScript, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TSX, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Vue, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Svelte, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Astro, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| HTML, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | 10 | 4 | t | t | t | t | t |
| CSS, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| SCSS, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Less, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSON, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSON with comments, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| YAML, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TOML, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Markdown, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | 10 | 4 | t | t | t | t | t |
| MDX, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | 10 | 4 | t | t | t | t | t |
| GraphQL, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| SQL, sqruff | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Shell, shfmt | t | t | t | t | t | t | t | 11 | t | t | 2 | t | t | t | t | 3 | t | t | t | t | 7 | t | t | t | t | t | t |
| GitHub workflow, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Go, gofmt | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Rust, rustfmt | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Java, google-java-format | t | t | t | t | t | t | t | 11 | t | t | 2 | t | t | t | t | 3 | t | t | t | t | 7 | t | t | t | t | t | t |
| Kotlin, ktlint | t | t | t | t | t | t | t | 11 | t | t | 2 | t | t | t | t | 3 | t | t | t | t | 7 | t | t | t | t | t | t |
| Swift, swift-format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| C, clang-format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | 12 | 4 | t | t | t | t | t |
| C++, clang-format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | 12 | 4 | t | t | t | t | t |
| PHP, mago | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Ruby, rubocop | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Dart, dart format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Terraform, terraform fmt | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Protocol Buffers, buf format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| **fmt --check** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| Python, ruff | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| JavaScript, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSX, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TypeScript, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TSX, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Vue, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Svelte, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Astro, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| HTML, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | 10 | 4 | t | t | t | t | t |
| CSS, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| SCSS, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Less, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSON, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| JSON with comments, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| YAML, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| TOML, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Markdown, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | 10 | 4 | t | t | t | t | t |
| MDX, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | 10 | 4 | t | t | t | t | t |
| GraphQL, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| SQL, sqruff | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Shell, shfmt | t | t | t | t | t | t | t | 11 | t | t | 2 | t | t | t | t | 3 | t | t | t | t | 7 | 4 | t | t | t | t | t |
| GitHub workflow, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Go, gofmt | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Rust, rustfmt | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Java, google-java-format | t | t | t | t | t | t | t | 11 | t | t | 2 | t | t | t | t | 3 | t | t | t | t | 7 | 4 | t | t | t | t | t |
| Kotlin, ktlint | t | t | t | t | t | t | t | 11 | t | t | 2 | t | t | t | t | 3 | t | t | t | t | 7 | 4 | t | t | t | t | t |
| Swift, swift-format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| C, clang-format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | 12 | 4 | t | t | t | t | t |
| C++, clang-format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | 12 | 4 | t | t | t | t | t |
| PHP, mago | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Ruby, rubocop | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Dart, dart format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Terraform, terraform fmt | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| Protocol Buffers, buf format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | t | t | 4 | t | t | t | t | t |
| **spell** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| Python, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| JavaScript, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| JSX, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| TypeScript, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| TSX, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Vue, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Svelte, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Astro, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| HTML, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| CSS, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| SCSS, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Less, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| JSON, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| JSON with comments, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| YAML, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| TOML, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Markdown, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| MDX, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| GraphQL, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| SQL, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Shell, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Dockerfile, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| GitHub workflow, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 13 | t | t | t | t | 13 | t | t | t | 13 | t | 4 | t | t | t | t | t |
| Go, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Rust, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Java, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Java, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Kotlin, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Swift, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| C, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| C++, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| PHP, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Ruby, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Dart, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Terraform, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| Protocol Buffers, typos | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| **deadcode** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| JavaScript, knip | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| TypeScript, knip | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Python, vulture | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Rust, shear | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | 17 | t | 14 | 15 | 3 | 17 | 17 | 17 | 5 | 17 | 4 | t | t | t | t | 16 |
| **i18n check** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| JSON, catalogs of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | 18 | 14 | 15 | t | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| YAML, catalogs of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | 18 | 14 | 15 | t | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| ARB, catalogs of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | 18 | 14 | 15 | t | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| PO, catalogs of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | 18 | 14 | 15 | t | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| **schema validate** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| JSON, schemas of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | t | t | t | t | 5 | t | 4 | t | t | t | t | t |
| YAML, schemas of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | t | 4 | t | t | t | t | t |
| TOML, schemas of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | t | t | t | t | 5 | t | 4 | t | t | t | t | t |
| **audit web --static-only** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| HTML, static audit of rasp | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | t | t | 3 | t | t | t | 5 | 10 | 4 | t | t | t | t | 16 |
| **audit web** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| HTML, Lighthouse | t | t | t | t | t | t | t | t | t | t | 2 | 19 | 19 | 19 | 19 | 19 | 19 | 19 | 19 | 19 | 19 | 19 | t | t | t | t | 16 |
| **ci** | | | | | | | | | | | | | | | | | | | | | | | | | | | |
| Python, ruff | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Python, ruff | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| JavaScript, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| JavaScript, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| JSX, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| JSX, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| TypeScript, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| TypeScript, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| TSX, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| TSX, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| Vue, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| Vue, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| Svelte, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| Svelte, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| Astro, oxlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| Astro, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| HTML, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | 10 | 4 | t | t | t | t | 16 |
| CSS, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| SCSS, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| Less, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| JSON, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| JSON with comments, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| YAML, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| TOML, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| Markdown, lychee | t | t | t | t | t | t | t | t | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 6 | t | t | t | t | t | 16 |
| Markdown, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | 10 | 4 | t | t | t | t | 16 |
| MDX, lychee | t | t | t | t | t | t | t | t | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 6 | t | t | t | t | t | 16 |
| MDX, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | 10 | 4 | t | t | t | t | 16 |
| GraphQL, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| SQL, sqruff | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| SQL, sqruff | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| Shell, shellcheck | t | t | t | t | t | t | t | t | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| Shell, shfmt | t | t | t | t | t | t | t | 11 | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| Dockerfile, hadolint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| GitHub workflow, actionlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | 8 | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| GitHub workflow, oxc | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | t | t | 4 | t | t | t | t | 16 |
| Go, go vet | t | t | t | t | 9 | t | t | t | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| Go, gofmt | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Rust, clippy | t | t | t | t | 9 | t | t | t | t | t | 2 | t | 8 | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| Rust, rustfmt | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 20 | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Java, checkstyle | t | t | t | t | t | t | t | t | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| Java, google-java-format | t | t | t | t | t | t | t | 11 | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| Java, pmd | t | t | t | t | t | t | t | t | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| Kotlin, ktlint | t | t | t | t | t | t | t | 11 | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| Kotlin, ktlint | t | t | t | t | t | t | t | 11 | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| Swift, swiftlint | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Swift, swift-format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| C, clang-tidy | t | t | t | t | t | t | t | t | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| C, clang-format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 12 | 4 | t | t | t | t | 16 |
| C++, clang-tidy | t | t | t | t | t | t | t | t | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| C++, clang-format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 12 | 4 | t | t | t | t | 16 |
| PHP, mago | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| PHP, mago | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Ruby, rubocop | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Ruby, rubocop | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Dart, dart | t | t | t | t | t | t | t | t | t | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| Dart, dart format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Terraform, tflint | t | t | t | t | t | t | t | t | t | t | t | t | t | 14 | 15 | 3 | t | t | t | 5 | 7 | t | t | t | t | t | 16 |
| Terraform, terraform fmt | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Protocol Buffers, buf | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | t | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |
| Protocol Buffers, buf format | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | t | 2 | t | t | 14 | 15 | 3 | t | t | t | 5 | t | 4 | t | t | t | t | 16 |

1. the engine is a part of rasp
2. no setting of a project asks this engine for a version
3. an empty file holds nothing that could be wrong
4. the engine is a part of rasp and reads the file once
5. the engine reads files of every size
6. a checker of links takes every text
7. the tool reads the syntax, and its findings are tested by its own reasons
8. a folder of this name is no source of the tool
9. a build has no time limit, so rasp waits for it
10. the formatter takes every text of this language
11. a formatter says nothing of a file that it leaves as it is
12. clang-format takes every run of tokens
13. a walk of typos leaves out folders with a dot
14. a walk passes over a link to nowhere, which has no text
15. a walk reads only regular files, and a pipe has no text of its own
16. the command takes no names of files
17. a source that is not read adds findings and hides none
18. a folder of this name is no catalog
19. the static audit, which has a row of its own, reads the file before the browser loads it once
20. rustfmt formats the whole file whatever version is asked for

FIX READY 5a80f59144e5c6cc2d2d0a1d2e1e332a3bf7e824
