# land-75: the last old branches and the way from 0.1.6

Work in progress. Base: `origin/train-69` at ed69aeb0, which holds main ca7944cbe.

## What went in

| Branch | Commit of its FIX READY line | Merge |
| --- | --- | --- |
| upgrade-path | ecdc35fd8b6a219db017d5e5b71b6b40c0ca5e2b | no conflict |
| embedded-scripts | ab3fdebcc6778dacfb5845b63d6f372297276ff8 | 763b55b27, one conflict |

## Conflicts and how both sides stay in force

- embedded-scripts, `site/src/data/guides/lint.ts`: train-69 describes `fixesApplied` and `filesFixed` in the same paragraph in which embedded-scripts says that warnings of ShellCheck stay warnings in a script inside of another file. Both sentences stand.

## Faults found and repaired

1. SQL without a dialect. `UNION DISTINCT` was already withheld on the base (AM02). A sweep over 26 statements found one more repair that not every dialect reads: AL01 wrote `FROM t AS x`, which Oracle refuses for a table. It is withheld when no dialect is set. Test: `a_fix_without_a_dialect_writes_only_what_every_dialect_reads` in `tests/sql_dialects.rs`.
2. A file with a NUL byte was called "not UTF-8 text". The message says now that it contains a NUL byte. UTF-16 without a mark is still called no UTF-8 text. Tests: `a_file_with_a_nul_byte_is_not_called_another_encoding` in `tests/honest_lint.rs` and `only_utf16_is_called_no_utf8_text_when_a_file_has_nul_bytes` in `src/engine.rs`.
3. `dart = "off"` and the other names that turn a tool off stood only in messages. The page about the configuration has a table of all of them, and the page about languages names the templaters `raw` and `placeholder`. Test: `the_configuration_page_shows_how_to_turn_every_tool_off` in `src/rules.rs`.
4. `rasp lint` waited forever when `.npmrc` or `pnpm-workspace.yaml` was a named pipe (from embedded-scripts). Only a regular file is read. Test: `a_pipe_in_the_place_of_the_npm_settings_holds_nothing_up` in `tests/lint_scripts_in_other_files.rs`.
5. The hint of upgrade-path about a folder with a broken `rasp.toml` named a pattern that does not match folders such as `app/[slug]`. The name is escaped. Test: `the_way_to_leave_a_folder_out_works_for_a_name_with_brackets` in `tests/per_file_config.rs`.
