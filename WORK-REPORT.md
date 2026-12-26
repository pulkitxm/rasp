# land-75: the last old branches and the way from 0.1.6

Work in progress. Base: `origin/train-69` at 8095b7629, which holds main ca7944cbe.

## What went in

| Branch | Commit of its FIX READY line | Merge |
| --- | --- | --- |
| upgrade-path | ecdc35fd8b6a219db017d5e5b71b6b40c0ca5e2b | no conflict |
| embedded-scripts | ab3fdebcc6778dacfb5845b63d6f372297276ff8 | 763b55b27, one conflict |
| shell-native | 9eb04eca528f4fe92ff1307fe92cd14032392b29 | bbe67fbad, one conflict |

## Conflicts and how both sides stay in force

- embedded-scripts, `site/src/data/guides/lint.ts`: train-69 describes `fixesApplied` and `filesFixed` in the same paragraph in which embedded-scripts says that warnings of ShellCheck stay warnings in a script inside of another file. Both sentences stand.
- shell-native, `_typos.toml`: both sides add folders to `extend-exclude`. The list holds all of them.
- shell-native and upgrade-path: upgrade-path promises that a variable for a tool that is built in now is named as one without effect. shell-native built shfmt in and did not name `RASP_SHFMT`. It is named now, tested by `a_variable_for_a_formatter_that_is_built_in_is_named` in `tests/infra_lint.rs`.

## Faults found and repaired

1. SQL without a dialect. `UNION DISTINCT` was already withheld on the base (AM02). A sweep over 26 statements found one more repair that not every dialect reads: AL01 wrote `FROM t AS x`, which Oracle refuses for a table. It is withheld when no dialect is set. Test: `a_fix_without_a_dialect_writes_only_what_every_dialect_reads` in `tests/sql_dialects.rs`.
2. A file with a NUL byte was called "not UTF-8 text". The message says now that it contains a NUL byte. UTF-16 without a mark is still called no UTF-8 text. Tests: `a_file_with_a_nul_byte_is_not_called_another_encoding` in `tests/honest_lint.rs` and `only_utf16_is_called_no_utf8_text_when_a_file_has_nul_bytes` in `src/engine.rs`.
3. `dart = "off"` and the other names that turn a tool off stood only in messages. The page about the configuration has a table of all of them, and the page about languages names the templaters `raw` and `placeholder`. Test: `the_configuration_page_shows_how_to_turn_every_tool_off` in `src/rules.rs`.
4. `rasp lint` waited forever when `.npmrc` or `pnpm-workspace.yaml` was a named pipe (from embedded-scripts). Only a regular file is read. Test: `a_pipe_in_the_place_of_the_npm_settings_holds_nothing_up` in `tests/lint_scripts_in_other_files.rs`.
5. The hint of upgrade-path about a folder with a broken `rasp.toml` named a pattern that does not match folders such as `app/[slug]`. The name is escaped. Test: `the_way_to_leave_a_folder_out_works_for_a_name_with_brackets` in `tests/per_file_config.rs`.
6. The layout and the lint of a shell file did not always agree on the kind of shell. ShellCheck follows the comment `# shellcheck shell=`, then the first line, then the ending of the file, and knows `ksh`. The port of shfmt follows the ending, then the first line, and knows neither the comment nor `ksh`, so `#!/bin/sh` with `# shellcheck shell=bash` and an array was clean for the lint and refused by the layout. When a script does not parse as the shell that shfmt picks, it is read once more as the one that ShellCheck picks. A script that shfmt accepts is formatted as before, and a dialect in the options or in `.editorconfig` always counts. Tests: `a_script_is_read_as_the_shell_that_it_names_when_the_usual_one_refuses_it` in `crates/rasp-shell/tests/format.rs` and `a_script_that_shellcheck_can_read_can_be_formatted` in `tests/shell_parity.rs`, which goes through every ending, first line and comment.

ShellCheck itself does not know `mksh` and says so with SC1008. That is its own answer on main too, and it stays.

## 0.1.6 against this branch on 54 public projects

34 Go modules, 10 npm packages and 10 Python packages, each with `check`, `lint`, `fmt --check`, `spell` and `deadcode`, the published program of 0.1.6 against the build of this branch.

- `check` and `spell`: the same exit code in all 54.
- `lint`: 13 projects were green with 0.1.6, and all 13 stay green. One more is green now (go-chi, a link to the root of a website is a note and no longer an error).
- The new checks of scripts in other files give 125 warnings and 2 errors. Both errors are in `package.json` of rxjs, `exit -1` in a script that npm runs with `sh`. That is a real fault: dash refuses that number.
- Exit code 2 instead of 1 in four projects for `lint` or `deadcode` or both, and in two for `fmt`: they hold files on purpose that no tool can read (a picture called `fake.js`, `Cargo.toml` files with an error, Python 2), and rasp names them instead of passing over them. This comes from the base and from upgrade-path, not from the scripts in other files.
