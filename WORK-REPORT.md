# Work report: rasp in editors (EDT5)

NOT FINISHED: stopped by WRAP-UP.md while the whole test suite was running. All repairs are committed and pushed here; only checks are left (see "Left to do"). The branch `editors-battle-5` has not been pushed yet, and this file has no READY line for that reason.

Base: settings-with-review (de3b7e76). main was still 1d51d125 at the end, so nothing had to be moved. Last commit of the work: 28bc4263. The commits after it on this branch hold only WORK-REPORT.md and WRAP-UP.md.

## What was wrong and what changed (one commit each)
1. e6f530a5 VS Code: `rasp.trace.server` wrote nothing. The messages now go to the log "rasp". Test in VS Code.
2. 65611798 VS Code: "Restart the Language Server" and a new `rasp.path` waited for ever for a program that never answers. A server that failed at its first start was started again behind the extension, so a restart left two and every finding showed twice. Tests in VS Code.
3. 389900b9 All editors: when ruff refused the config, only `error: invalid value '[lint]` was shown, without the name of the wrong key. Test `a_setting_that_ruff_does_not_know_is_named`.
4. a19987e3 All editors: `[spell] exclude` was ignored in the editor. Test `a_file_left_out_of_spelling_shows_what_a_run_on_the_project_finds`.
5. bf69c606 All editors: many configs that `rasp watch` follows were not watched, such as `tsconfig.base.json`, `.eslintrc`, `Gemfile`, `composer.json`, `go.work`. Findings stayed old. Test `every_config_that_watch_follows_is_watched`.
6. 28bc4263 Site: the guide named only `rasp.path`. It names every setting and command now, and how to bring a server back in Neovim (`:edit`) and Helix (`:lsp-restart rasp`). Test `the_pages_name_every_setting_and_command_of_the_extension_for_vs_code`.

## Measured with a release build of this branch (LTO off, as the job "No command gets slower" builds it)
- Ten minutes of fast typing, two at once, while a compile was running: requests/models.py 7,488 changes, findings after p50 42 ms, p95 98 ms, at most 182 ms. An rxjs test file 7,498 changes, 37, 91 and 163 ms. 598 format and code action requests each, none unanswered, no errors. The server stayed at 27 to 30 MB from start to end.
- `scripts/lsp.py latency` on five projects: after a change p50 20 to 33 ms, p95 at most 50 ms.
- 5 MB TypeScript file: first findings 0.6 s, format 1.4 s, last typed version 0.5 s, about 107 MB at most. In VS Code a save with format and fix all took 4 to 5 s (measured with 0.1.10).
- `scripts/bench.py count` against the base: 29 commands, none more than 0.1% apart; binary size the same.

## Editor compared with the terminal
- `scripts/lsp.py compare`, saved and `--unsaved`: 125 files of express, requests, rxjs, starlight and turborepo, 141 findings, 5 differences. All are files the project excludes or a lock file, which a run on the whole project skips too.
- VS Code 1.151.1: 22 files each. express, starlight and turborepo all the same (the first two with a debug build), rxjs and requests 21 of 22; the other file is excluded by the project.
- 660 quick fixes on old versions of requests, vue and tornado: 652 findings went away. The 8 others were not all looked at one by one; those printed are mostly `elif` chains where the next branch raises the same rule.
- Neovim 0.12.1 and Helix 25.07.1, set up as the guide says: findings, format on save, fixes, broken file, config change, killed server.
- Zed: clippy for wasm32-wasip2 passes. The extension was not run inside Zed.

## Checks that passed
- cargo fmt --all --check; cargo clippy --all-targets -- -D warnings; scripts/clippy-elsewhere.py for Windows and macOS. Plain `cargo check --target x86_64-pc-windows-msvc` does not work here, because psm needs a C compiler for Windows.
- npm test of the extension in VS Code, tsc, the site build, and rasp fmt, lint, check and spell.
- tests lsp (110) and docs_match (9), watch, config and spell tests. lsp was not run again after the last change of bf69c606, which only changed how the new unit test reaches a function.
- All 18 test files that take permissions away, honest_files included, as a user that is not root.

## Whole test suite: stopped part way
`cargo test --workspace --no-fail-fast` ran in the order of the alphabet up to `fmt_markdown_headings`: 4,978 tests passed, among them the unit tests of the program, and 29 failed.
- 28 need knip or vulture, which were not installed here.
- `only_a_blank_line_after_a_node_stays_a_blank_line` in `fmt_js_unformatted` failed with `{"endOfLine":"auto"}`. Not looked into and not tried on the base. This branch does not touch the formatter.

## Left to do
1. Find out whether that last test fails on the base too.
2. Run the test files after `fmt_markdown_headings`, and the deadcode tests with knip and vulture installed.
3. Push `editors-battle-5` at 28bc4263 with this report and its READY line, then delete this branch.

## Noticed, not repaired
- VS Code itself drops a save, without a word, when the text changes in the first moments of a save with a fix on save. A made-up server that always answers correctly loses saves the same way (2 of 24), so rasp is not the cause.
- VS Code registers format on save a few seconds after its start. A save before that is not formatted.
- A build with fat LTO needs more than 10 GB of memory and was killed twice here.

## For the release notes
- VS Code: `rasp.trace.server` works, and a restart or a new `rasp.path` always replaces the server.
- Editors leave out what `[spell] exclude` leaves out, name the setting that ruff refuses, and check again when any config changes that `rasp watch` follows.
