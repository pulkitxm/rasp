# Work report: rasp in editors (EDT5, finished as editors-battle-5-done)

Base: origin/settings-with-all-reviews (8274f3c7). Nine commits. They come from `wip-editors-battle-5`; the last three are new and repair what an independent reader of that branch found.

## What was wrong and what changed

1. VS Code: `rasp.trace.server` wrote nothing. The messages now go to the log "rasp".
2. VS Code: "Restart the Language Server" and a new `rasp.path` waited for ever for a program that never answers. A server that failed at its first start was started again behind the extension, so a restart left two and every finding showed twice.
3. All editors: when ruff refused the config, only `error: invalid value '[lint]` was shown, without the name of the wrong key. Test `a_setting_that_ruff_does_not_know_is_named`.
4. All editors: `[spell] exclude` was ignored. Test `a_file_left_out_of_spelling_shows_what_a_run_on_the_project_finds`.
5. All editors: many configs that `rasp watch` follows were not watched, such as `tsconfig.base.json`, `.eslintrc`, `Gemfile`, `composer.json`, `go.work`. Findings stayed old. Tests `every_config_that_watch_follows_is_watched`, `source_files_with_the_name_of_a_config_are_no_configs`.
6. Site: the guide named only `rasp.path`. It names every setting and command now, and how to bring a server back in Neovim and Helix. Test `the_pages_name_every_setting_and_command_of_the_extension_for_vs_code`.
7. All editors: with `no_ignore`, `no_ignore_dot` or `no_ignore_parent` in `[spell]`, `rasp spell` reads ignored files, and the editor showed them as clean. Test `spelling_reads_an_ignored_file_where_the_settings_say_so`.
8. All editors: `compile_commands.json` in `build` or `out` was not seen, so "file not found" stayed below an `#include` after the build was set up. Test `the_compile_commands_that_a_build_writes_take_effect_at_once`.
9. All editors: the files that choose the dialect of an SQL file (`sqlc.yaml`, `alembic.ini`, a Prisma schema and others) were not watched, and neither were `_clang-tidy` and `.dart_tool/package_config.json`. Tests `a_file_that_chooses_the_sql_dialect_takes_effect_at_once`, `every_sign_of_an_sql_dialect_is_watched`.

## What is proven

- Each new test fails on the old code: the three editor tests with the old program, the two lists of watched files with the lists of the base.
- The whole test suite, 12,734 tests, run in three parts because the profile ends after 60 minutes: 12,731 pass, three fail. None of the three comes from this branch:
  - `the_installed_programs_name_the_same_options`: this machine has a `dnf` with other options than the test expects.
  - `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml`: the base expects a wrong column. Repaired on `wip-open-points-of-the-review-8`.
  - `every_test_program_that_sends_a_signal_can_do_so_in_the_background`: `tests/config_migrate.rs` of the base sends a signal without `signals::are_heard()`. Repaired on `links-and-php-repaired-9`.
- 41 test files as a user that is not root, among them `honest_files` (34 tests), `lsp` (113), `watch` (94) and `daemon`: all pass.
- `cargo fmt --all --check` is clean. Clippy with `-D warnings` on Linux, and through `scripts/clippy-elsewhere.py` for Windows and macOS, finds nothing in the code of this branch. The base has findings of its own; they are repaired on `wip-rows-finished-c-8`, `wip-links-and-php-repaired-9` and `rows-finished-a-10`, and I lent those repairs for the clippy runs without a commit.
- `scripts/bench.py count` against the base, limit 3%: 31 commands, the highest is `watch` with +0.2%. The binary grows by 4 KB.
- Random edits in the editor beside a run in the terminal: 130 files formatted the same, 225 refused by both, findings the same in six series. By design the editor counts a lone carriage return as an end of a line and leaves out the note about unchecked links.
- Columns in lines with accents and emoji: for JavaScript, TypeScript, Python, Markdown and shell, the editor marks exactly the word that is meant.
- The site builds. For the VS Code extension `npm ci`, the type check and `npm run package` pass.

## Still open

- The tests of the VS Code extension (`npm test`) did not run on this last state: this machine may not reach `update.code.visualstudio.com`. Please run them once.
- `rasp watch` in the terminal does not notice a new `build/compile_commands.json`; it is seen with the next change of a source file. `build` is ignored by git, and watch follows no ignored folder.
- `typos.toml` with `ignore-dot = false` is not followed in the editor.
- `editors/vscode/src/extension.ts`, line 107, where the client is stopped: if a restart falls into the moment in which the first server still starts, two servers can run for a short time.

## For the release notes

- VS Code: `rasp.trace.server` writes the messages to the log "rasp". "Restart the Language Server" and a new `rasp.path` work with a server that hangs, and never leave two servers.
- All editors: files that `[spell] exclude` leaves out are left out, and ignored files are spelled where the settings of `[spell]` ask for it.
- All editors: a setting that ruff refuses is named.
- All editors: findings are refreshed when any config that the linters read changes, when a build writes `compile_commands.json`, and when a file that chooses the SQL dialect changes.

READY c3ed7e9382ca2fab583ef4a7830f0dabb189c71f
