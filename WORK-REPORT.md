# AGT5: coding agents use rasp

STATE: wrapped up early on request (WRAP-UP.md). Everything is on wip-agents-use-rasp-5, nothing on agents-use-rasp-5. Base: settings-with-review (de3b7e76); main had not moved (1d51d125). There was no READ-FIRST.md.

## Done

Read each commit from `git log origin/settings-with-review..` : one per fault, with what was wrong and what its test proves. By area: MCP server and its guide, rasp init, skills, explain, lint and fmt (count of files without a linter, fixable, `--staged`), ci and ci import, hooks, i18n, spell, env check, deploy, deadcode, doctor, plan, loc, grep, config migrate, static audit.

## Proven on the last commit before this report (Linux, as root)

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean. After that clippy run only text in three examples under tests/fixtures/docs changed.
- Unit tests of the program (`--bin rasp`): 1,698 passed, 0 failed, 11 ignored.
- 26 test files, 730 tests, 0 failed: config_migrate other_setups audit native_rules check_fix_values hooks hooks_migrate_pre_commit ci_import pipelines pipeline_inputs ci agents mcp_unread i18n deploy spell_left_out output_formats skills skills_match docs_match docs_examples deadcode_rust deadcode_folders doctor_cli loc_cli grep_stdin.
- About 20 commits earlier, before the last steps in migrate, audit and fmt: also green in rule_ids ci_hooks env_schema spell_own_table spell_fix i18n_projects i18n_same_key scoped_files workspaces, and in every test of `deadcode_*`, `doctor_*`, `loc_*` and `pipeline*` that does not need knip or vulture.
- The single commits were not built one by one: some were split from one tested tree, and the steps called "Unfinished" are finished by later commits and pass now.

Nothing is half done.

## Left to do before this can be taken

1. Measure the instructions with `scripts/bench.py count` against the base, limit 3 %. Nothing of this branch was measured that way. Look at `rasp loc` first: a debug build needed 16 % more in mini-redis before the search for a NUL byte went to memchr, and it was not measured again. Then doctor (+1.0 to +2.0 % in the same rough comparison), deadcode (+0.9 to +1.2 %) and lint (it counts files without a linter).
2. `cargo test --workspace --no-fail-fast`: never run.
3. `cargo check --all-targets --target x86_64-pc-windows-msvc`: tried, it stops in the build script of psm, which wants a C compiler for Windows. CI uses `python3 scripts/clippy-elsewhere.py`, which was not run. New code that differs by system: `crates/rasp-grep/src/flags/hiargs.rs` uses rustix on unix only.
4. tests/honest_files.rs and the other tests that take a permission away, as a user that is not root: never run.
5. The tests against knip and vulture (12 files `deadcode_*`) need `scripts/install-parity-tools.sh`. They stop here with "knip must be installed". src/deadcode/js/mod.rs changed, so they matter. tests/links_parity.rs needs RASP_PARITY_LYCHEE and checked nothing here.
6. tests/grep_parity.rs has 4 failures here (colors, errors_and_special_modes, filtering_and_walking, output_shapes) with ripgrep 14.1.0, which does not know an option used there. Not compared with the base.
7. Squash "Keep unfinished work", "Report on the work so far" and the two "Split long functions" commits as you like, and take WRAP-UP.md out.

8. Also never run: a build with `--no-default-features`.

## To review

- One row of an existing unit test in src/rules.rs changed: for two em-dashes in a row it expected two fixes that gave `a, , b`, and now expects none.
- `workspaces = true` runs a task in the root package too. That changes what existing projects run.
- `slow command | rasp grep x` prints one line on stderr after a second without text. `--no-messages` turns it off.

## Decisions

- Another session works on the same task on the branch wip-agents-use-rasp. Its clean commits are part of this branch, cherry-picked onto the base with the review repairs, so that only one of the two branches has to be taken. Its commit "Keep unfinished work and the report" is not in it. Its "Refuse an empty path in the MCP tools" is left out, because a commit here does the same.
- A plain `rasp lint` still repairs files when the ruff config has `fix = true`: that is documented and has tests. Only runs that promise to look (MCP, `rasp ci`, the editor, `--staged` without `--fix`) no longer do.
- `-q` still hides which files were not checked: a test fixes this as meant. The setup skill now says so.
- A file named on the command line is checked although it is excluded, as documented. The git hook was repaired instead, so that it does not name such files.
- MCP answers still carry each result as text and as structured content: the protocol asks for it for older clients.

## How it was tested

40 public projects that never saw rasp, split among four helpers that had only the skills, `--help` and the MCP server: set up, find and repair faults, run the checks, deploy to a made-up target. Every MCP tool was compared with its command, with wrong arguments, cancelled calls and eight calls at once. About 75 places were written down with a reproduction; each commit names the fault and what its test proves.

## Looked like faults, are none

- MCP `ci` and `rasp ci` do share their cache. The difference came from Python, which sets `LC_CTYPE` for the programs it starts, and the task ran `date`, which depends on it.

- Keys beside `$ref` in draft-07 schemas: a test asks for what rasp does.
- The table of `rasp i18n check` is left out with `-q`: a test asks for it.

## Still open

- A regional locale that falls back to its language (`de-AT` to `de`) still counts as incomplete. It depends on the library, so it would need a setting of its own.

- Kotlin: the ktlint version that Spotless pins is not followed, and no line says so (okio: 4,910 errors in a project that is clean with its own version). JVM files belong to another session.
- `rasp fmt --check` names a file that should have been checked twice, as a warning and in the list at the end.
- `rasp check`, `rasp deadcode` and `rasp i18n check` print megabytes in very large projects; `-q` is the short form for the first and the last.
- The hooks for coding agents run `rasp check` only, not lint or fmt. Their text says so now.

## For the release notes

- Coding agents: `rasp init --agents` brings older skills up to date and names a file it keeps. MCP answers say when nothing was looked at, count what they leave out of each list and carry the warnings of the command as `notes`. Calls keep the order in which they arrive, a cancelled call writes nothing, and an empty path is an error. `explain` knows every rule id that a finding can have.
- `rasp lint` counts the files of languages that have no linter in rasp, and `--output-format json` has them as `withoutLinter`. `rasp ci` says when a step looked at no file.
- With `fix = true` in the ruff config, `rasp ci`, the editor, the MCP server and `rasp lint --staged` no longer write files.
- `rasp lint --staged` and `--changed` leave excluded and vendored JavaScript alone, and a git hook that is only a rasp command gets no excluded file.
- Findings in Ruby and PHP files say whether `--fix` repairs them.
- `rasp fmt` refuses TOML whose syntax error it used to remove, and says why it skipped files.
- `rasp ci --job lint` runs the step of rasp also when a hosted job has that name.
- Links to `#user-content-...` in Markdown are no longer reported when the heading exists.
- `rasp i18n`: extracted text gets the placeholders and escapes of the project's library, `placeholder-mismatch` compares names and not their number, and locale files of a variant such as `ca-valencia` are checked.
- `rasp spell` leaves translations that are not English alone.
- `rasp deploy`: the plan names the way back from the new commit, `--if-new` says when a commit was rolled back, and the last line says what is live after a failed check.
- `rasp env check` warns when there is no .env file.
- `rasp deadcode --fix` keeps a Rust dependency that only derived code needs, or whose library has another name than the package; such a finding is a guess (`"guess": true`). Packages outside the workspace are named (`not_checked`), a Cargo.toml without Rust files gives nothing.
- Changed behaviour: `workspaces = true` also runs the task in the root package. `rasp plan` says why a task is never cached (`reason`).
- `rasp grep` says so when it has waited a second for text on stdin (Linux and macOS).
- `rasp ci import` imports a shared job once, imports `composer update` when the lock file is ignored, names versions that only GitHub knows and gives true reasons for what it leaves out.
- `rasp doctor` says "not checked" or "read only as text" where no rule knows the language (`coverage`, `summary.onlyText`), and judges Python scripts without an ending.
- `rasp loc` leaves out binary files such as compiled `.mo` catalogs.
- `rasp check` and `rasp lint` show no source line of `.env`, `.netrc`, keys and other files with credentials.
- `rasp check --fix` leaves an em-dash alone beside other punctuation and in text that may not be English.
- `rasp config migrate` counts only what it moved, works with `devEngines`, and moves the other configs when the ESLint config cannot be read (exit 2).
- The Prettier plugins for Svelte and Astro no longer cause a warning. Vite+ settings in a Vite config do.
- `rasp hooks install --force` works again after husky rewrote its hooks. `rasp hooks migrate` names the setting for the 500 KB limit.
- `rasp audit web --static-only` follows `--page`, `--include` and `--exclude`, and says what it does not report.
- `rasp schema validate` keeps its cache out of git.
- `rasp explain` and the MCP tool know the rules of `rasp i18n check`, and MCP `i18n_check` lists at most 50 locales.
