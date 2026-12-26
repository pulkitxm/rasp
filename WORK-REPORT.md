# EMB: lint the shell scripts that live inside of other files

## Result

`rasp lint` now also checks the scripts in makefiles, GitLab and CircleCI configs, composite actions, `package.json` and Markdown blocks that start with a `#!` line. Each kind is described in DIVERGENCES.md under "Shell: the scripts inside of other files are checked", with the findings that stay off, the reason for each, and how to turn a kind of file or a folder off.

The code comes from `wip-shell-ready-2`: `src/tools/shell/embedded/{makefile,markdown,pipelines,text,yaml}.rs` and the test file. Nothing was taken from `crates/rasp-shell/src/lint`, that folder was not opened, and the source of ShellCheck was not read. ShellCheck is only started as a program.

## Decisions

- Levels: only what ShellCheck calls an error is an error in these files. Its warnings do not fail the run, unlike those in a shell file. With them, 145 of about 310 public projects would have turned red, mostly over SC2046 in lines such as `go test $(go list ./...)`. SC1035, SC2045 and SC2068 are warnings too, because `!(cmd)`, `for f in $(ls)` and a bare `$@` do what was meant for most values. A user can raise any rule in `[rules]`.
- A missing, crashing or slow ShellCheck gives a warning for these files and leaves the exit code alone, so a project without shell files does not turn red on a machine that cannot download it.
- YAML that does not parse is counted as skipped. It does not fail the run, except with `--strict`, where a file that was not checked always counts.
- `lint --fix` never changes these files.
- npm scripts use the shell that `.npmrc` (`script-shell`) or `pnpm-workspace.yaml` (`scriptShell`) names.
- A makefile with `include`, or a `.mk` file, without a `SHELL` of its own is checked as bash: the other makefile may set the shell.
- Scripts of only simple words (`tsc && jest --ci`) are not given to ShellCheck. Compared over all projects with this shortcut turned off: one finding was missing (SC2285 for `A += b`), and the shortcut now leaves such lines to ShellCheck.
- `src/watch/depends.rs`: watch mode checks these files again when a `.shellcheckrc` changes. A change of `script-shell` in `.npmrc` is seen by the result cache, but watch mode does not start a run for it.

## Finish line

Checked on 338 public projects (from the Go proxy, gitlab.com, npm and PyPI, because this session could not read other repositories on GitHub) that have at least one file of these kinds:

| Kind | Files in the projects | Files with findings | Projects with findings | Findings | of which errors |
| --- | --- | --- | --- | --- | --- |
| Makefiles | 992 in 228 | 304 | 138 | 995 | 5 |
| GitLab | 288 in 49 | 162 | 43 | 2773 | 6 |
| CircleCI | 49 in 37 | 25 | 24 | 528 | 0 |
| Composite actions | 182 in 40 | 64 | 22 | 219 | 0 |
| `package.json` | 358 in 137 | 30 | 26 | 65 | 4 |
| Markdown | 153 in 80 | 19 | 14 | 48 | 0 |

- Places: a script compared the text at the reported line and column of the findings with what their rule is about (a `$` for SC2086, a backtick for SC2006 and so on). None stood in the wrong place. Rules without such a sign were checked by eye with the points below.
- Truth: every finding that is an error was read in its file. The findings of the rarer rules were read as a list of rule, place and text, and opened in the file where the line alone did not settle it. Each was true. 350 findings of SC2155, SC2336, SC2038, SC2164 and SC2129 were compared by a script with the command they are about, and all fit. Of the four most frequent rules (SC2086, SC2046, SC2035, SC2006: 3892 findings) only a sample was read, so for those "every finding is true" rests on the sample and on the comparison of places. The false findings that turned up on the way are in the list below, fixed.
- No file with a finding for POSIX `sh` names another shell that was overlooked.
- Compared with a build of main (ca7944cbe) on the same projects: no older finding is gone or changed, and no other finding is new. The exit code changed in 7 of 338 projects, each because of an error of ShellCheck: two redirections at once from an unquoted `>=` (ase), `$((` for `$( (` (kernel-tests), `AR==llvm-ar` (flux), a recipe cut off by a missing backslash (pachyderm), an unbalanced quote (mymove), a quoted glob in a `for` (cluster-api; it still works by luck, because the variable is not quoted later) and `exit -1` in `sh` (rxjs).
- 4 files were skipped as invalid YAML: 1 is broken for every reader, 3 of cryptsetup have a `]` in the column of its parent, which YAML forbids and other readers accept.

## Faults found on the way and fixed

1. YAML with very many levels overflowed the stack and ended rasp. Such a file is refused at 100 levels now (test `a_file_that_is_no_yaml_is_named_and_does_not_stop_the_run`, unit test `hidden_levels_are_refused_and_wide_files_are_read`). The YAML formatter has the same guard at 4000 levels, on its larger stack (test `hidden_levels_do_not_stop_the_formatter_or_the_linter`).
2. A line with a tab after `include`, `export` or `define` was taken for a recipe. GNU make 4.3 reads an assignment there.
3. A recipe that goes on behind a conditional was lost when the branch held a line such as `$(error ...)`.
4. PowerShell inside of `if (...)`, `$(...)` and pipes was taken for bash.
5. npm entries that are only notes were checked.
6. My own change made workflows and Dockerfiles need `endLine` in ShellCheck's answer. Existing tests found it.
7. Looking up a linter read the name of each file twice (`python fmt warm` +2.6%, now +0.7%).

2 to 5 have cases in the unit tests of `makefile.rs` and `pipelines.rs` and in `tests/lint_scripts_in_other_files.rs`.

## Numbers

- `scripts/bench.py count` against main, built as in CI: the largest change is `fmt warm` with +1.0%, then `python fmt warm` with +0.7%. All others are at +0.4% or less. The binary grew by 0.1%. The measured build is one commit older than the last change, which only touches the reading of makefiles.
- All 338 projects without a cache, three at a time on a busy machine: 11.3 s in total before, 57.0 s after (sums over the projects). The difference is the time of ShellCheck. All pieces of a project share a start, at least 64 to a start, and a repeat run takes them from the cache.
- Tests of the old branch: 15 of its 17 failed on main. 13 are here under their names, some of them with other expected levels. 3 are here in a changed form under another name, 1 is gone (next section), and 7 are new, so there are 23.

## Tests of the old branch that say something else now

- Broken YAML is counted as skipped with exit code 0. The old test wanted "could not lint" and "incomplete", and exit code 2 for a named file, so `only_a_broken_file_that_was_named_stops_the_run` is gone, `a_file_that_cannot_be_read_is_not_reported_as_clean` became `a_file_that_is_no_yaml_is_named_and_does_not_stop_the_run`, which also names the file, and `a_rule_that_is_off_also_silences_a_broken_file` became `a_kind_of_file_a_folder_or_a_rule_can_be_turned_off`. Whoever merges this should look at this choice: a broken pipeline file no longer makes a run incomplete.
- SC2046 no longer gives exit code 1 (`a_fix_from_inside_the_folder_leaves_the_file_alone`).
- A mistake in `.shellcheckrc` (SC1107) is not reported again for these files (`settings_name_the_shell_and_their_errors_stay_in_their_file` became `settings_name_the_shell`).

## Checks

On the last commit before this report, unless noted:

- `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, the two clippy commands of CI (workspace, vendored crates) and `scripts/clippy-elsewhere.py` (Windows and macOS) pass.
- `cargo nextest run --locked --no-default-features --bin rasp --profile parts`: 1124 passed.
- `cargo nextest run --workspace --no-fail-fast` (in place of `cargo test`, as CI does): 9092 run, 9088 passed, 4 failed for the reasons below, 13 are ignored in the code.
- `tests/lint_scripts_in_other_files.rs` (23 tests) and the unit tests of `embedded` (23): 30 runs each while the full run kept all cores busy, no failure.
- As a user that is not root, four commits earlier: honest_files, hostile_trees, scoped_files, unchecked_files, left_files_fail, agents, cache_clean_together, ci_linters, ci_unchecked, fmt_unchecked, java_closed_files, mcp_unread, proto_bare_system, daemon and lint_scripts_in_other_files pass. watch: 77 passed, 3 failed (below).

## Every test that failed at some time, and why

- In the last full run: `oxlint_parity` `help` and `help_short`. They compare with the official program, which was installed from npm here; its launcher prints the usage line differently. The help text of main and of this branch is the same.
- In the last full run: `grep_parity` `errors_and_special_modes` and `patterns_and_matching_modes`. The ripgrep built here had no PCRE2. With PCRE2 all 9 tests pass.
- In the first full run, 97 failures: tests that compare with knip, vulture, oxlint, ruff, ripgrep and prettier, which were not installed or had another version. With the versions of CI they pass, but for the four above.
- watch as a user that is not root: `a_rust_file_that_is_saved_while_git_works_is_fixed_afterwards`, `findings_in_a_crate_that_stops_compiling_are_not_called_fixed`, `a_fix_that_could_not_be_taken_out_is_named`. That user has no cargo here. They pass as root. daemon failed at first because the folder for its files was not writable, and passes since.
- `lint_actionlint_without_flow`, three of `shellcheck_batch_limit` and `turned_off`: fault 6 above, fixed.
- One test of `shellcheck_without_flow` failed while `RASP_SHELLCHECK` was set in the environment, and passes without it.
- New tests failed while they were written because of wrong test data, and once because the link checker could not read a certificate file. The test does not start it any more.

## Not tried

- macOS and Windows: only clippy for them ran. `cargo check --target x86_64-pc-windows-msvc` stops in the C code of a dependency, because the compiler of Microsoft is missing here.
- `rust_unchecked` as a user that is not root, for lack of cargo.
- Projects that are only on GitHub and in none of the four sources above.

FIX READY ab3fdebcc6778dacfb5845b63d6f372297276ff8
