# Work report: coding agents use rasp (AGT5)

Base: settings-with-all-reviews (8274f3c7). First comes "Write six places of the new base as clippy asks", which repairs five clippy errors in the program and one in a test that the base has. The branch audit-web-battle-5-done starts with the same commit, so a merge of both has it once. Both branches merge without a conflict.

There was no READ-FIRST.md for this branch. New readers went through the whole change and proved the faults below; each is repaired in a commit of its own.

## What the branch changes

One commit per fault, each with what was wrong and what its test proves: `git log --format=%B rows-finished-c-8..agents-use-rasp-5-done`. By area: MCP server and its guide, rasp init, skills, explain, lint and fmt (count of files without a linter, fixable, `--staged`), ci and ci import, hooks, i18n, spell, env check, deploy, deadcode, doctor, plan, loc, grep, config migrate, static audit.

## What the new readers found, all repaired

`rasp ci import`, the largest group (17 projects from PyPI and 60 crates with their workflows, and the older 40 projects again):

1. A test run that shared its line with an `echo` was left out.
2. Python, Perl and Ruby code behind joined flags (`python -Ic "..."`) was taken for a script file, and a script behind `python -I` was not looked at, so one that uploads with twine became a local task. Proof: `code_behind_joined_flags_is_no_script`; attrs and structlog.
3. `python -m tox -- -rfsEX` was read as if tox ran the words behind `--`. Proof: `what_follows_two_dashes_belongs_to_a_test_runner`; coverage.py.
4. A job whose remaining steps only set up a Python environment became a task that proves nothing. Proof: `an_environment_or_a_script_that_only_installs_is_preparation`; anyio and starlette.
5. A step that prints `make --version` was left out because rasp looked for a Makefile, and the job with it; crate jobserver.
6. When `rasp init --local-ci` could import nothing, it said that the hooks are set up and that `rasp ci` runs its own checks, also when hooks of somebody else were kept and when rasp.toml had a ci pipeline.

`rasp lint`, `rasp plan`, MCP:

7. `--no-fix` and `--staged` were refused together, and agents use both.
8. `rasp plan build` ended with "cycle" in a Cargo workspace whose tests need a package that depends on the tested one, which Cargo allows. Only the dev dependency is left out, and only where tasks would go in a circle. A chain of 600 crates takes 0.30 to 0.44 s, before 0.42 to 0.58 s.
9. A lint task without `--fix` in its arguments changed files when the ruff config has `fix = true`.
10. A PHP finding was called fixable when `--fix` does not repair it.
11. An MCP call that waited for an earlier one looked for changed files before its turn and so missed what the earlier call wrote. The guide now says which calls do not wait.
12. A link to a heading whose own id starts with `user-content-` was reported as broken.

`rasp i18n`:

13. A namespace of several words (`user-profile.en.json`) was taken for a part of the locale.
14. `extract` lost the text of string literals between two texts.
15. `extract` wrote characters that the library reads as syntax without an escape, and turned `{name}` of an i18next project that is set to single braces into `{{name}}`. Checked with 2,400 random texts read back by each of three libraries.

Others:

16. `rasp config migrate` moved `.oxlintrc.json` although the ESLint config that is merged into it could not be read. The next run then left the rules of ESLint out for good, with exit code 0.
17. `rasp env check` did not say that no .env file was found when the example has another name.
18. `rasp deadcode fuzz` looked at nothing and ended with 0 when the workspace around the folder does not list it. `--fix` also told people to run `cargo fetch` for crates from git, which changes nothing.
19. `rasp deploy` gave the advice to commit a new folder that holds only a file with secrets, and a second `--rollback` in a row went back to the release that the first one had just taken away.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- The whole suite as CI runs it, on a merge of this branch with audit-web-battle-5-done: all 12,852 tests ran, 8,086 before the time limit of an hour, then the rest. Ten tests about this branch failed and are repaired: a script behind `python -I` that nobody looked at, two faults of the branch itself (several folders named to `rasp deadcode` dropped a JavaScript project that no workspace lists; a plain `rasp lint` said "not fixed" although nobody asked for a fix), two skills that were longer than 450 words, and six tests whose expectation or project did not fit. All of them pass in a second run.
- Two tests fail on the base as well: `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` (repaired on rows-finished-c-8) and `every_test_program_that_sends_a_signal_can_do_so_in_the_background` (repaired on check-the-new-base as fafec1b7).
- As a user without root, every test file that takes a permission away: all pass, among them honest_files 34, daemon 33, deploy 36, i18n 43, left_files_fail 53, unreadable_configs 14 and ci_import 137 of 138. The one test of ci_import, rust_killed_fix and rust_unchecked need `cargo`, which that user cannot start here; they pass as root.
- `scripts/bench.py count` against the base, same merge: no command needs more than 1.4% more instructions, the program is 0.2% larger. The first count found fmt warm +8.8%, spell warm +3.5% and deadcode of Python +8.8%; they are +0.0%, +0.9% and -0.0% now. The causes were a comparison of all settings for each file, a name of the language for files that hold no texts, and a second walk through the folder.
- Official tools: `tests/links_parity.rs` with lychee 11 of 11, and 2,400 random texts of `rasp i18n extract` read back by three libraries.
- Clippy for macOS is clean. For Windows it finds one thing, in the base (with the repair below it is clean, all tests included): `has_told_that_it_waits` in src/skipped.rs is not used there. check-the-new-base has the repair.

## To review

- Some tests of the base removed a crate that is not downloaded (`line_endings_of_a_mixed_manifest_stay`, `deadcode_keeps_what_a_crate_with_closed_code_may_use` and two in tests/deadcode_folders.rs and tests/deadcode_parity.rs). That is only a guess now, so they have the crate in `vendor`.
- Four tests of the base expected what these commits change on purpose: `plan_parallel_sets...` (the plan names why a task is not cached), `every_file_left_as_written...` ("1 file skipped (1 <reason>)"), `extract_escapes_what_each_library_reads_as_syntax` (both forms read back the same with intl-messageformat 10) and `a_page_about_a_licence_or_terms_is_fixed` (a .hbs file without a line break at its end is accepted, so the test uses blanks at the end of a line).
- One row of an existing unit test in src/rules.rs changed: for two em-dashes in a row it expected two fixes that gave `a, , b`, and now expects none.
- `workspaces = true` runs a task in the root package too. That changes what existing projects run. A package.json at the root is still left out, because that is where such a task is started from.
- `slow command | rasp grep x` prints one line on stderr after a second without text. `--no-messages` turns it off.

## Decisions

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

## Limits that stay

- A dev dependency is left out of the order of tasks only for Cargo. Dependency groups of uv, devDependencies of JavaScript and Go still give the cycle error.
- With ruff `fix = true` a task with `--fix-suggestions` repairs only what the suggestions cover. The MCP tools `audit` and `audit_fix` do not hold a place in the row of calls.
- A package outside the members of a Cargo workspace is a project of its own, but still uses the shared dependencies and ignore lists of that workspace. `.oxlintrc.json` also stays when Node is missing.
- String literals at the start or end of a text stay in the code in `rasp i18n extract`. One row of an existing unit test changed for the escapes: `{x}` is now `{x} or {{who}}`, with a new row beside it.

## Still open

- A fmt task in rasp.toml with `args = ["--check"]` ends with "cannot be used multiple times", exit 2.
- A link `docs/#own` to `<a id="own">` in the README of that folder is reported as missing.
- MCP `audit` does not wait for an earlier `format`.
- `en-user-profile.json` is read as the locale `en-user`; rasp says so. A JSX text of only `&quot;Hello&quot;` is not extracted, and a line break of JSX between text and `{name}` becomes a blank.
- A regional locale that falls back to its language (`de-AT` to `de`) still counts as incomplete. It depends on the library, so it would need a setting of its own.
- Kotlin: the ktlint version that Spotless pins is not followed, and no line says so (okio: 4,910 errors in a project that is clean with its own version). JVM files belong to another session.
- `rasp fmt --check` names a file that should have been checked twice, as a warning and in the list at the end.
- `rasp check`, `rasp deadcode` and `rasp i18n check` print megabytes in very large projects; `-q` is the short form for the first and the last.
- The hooks for coding agents run `rasp check` only, not lint or fmt. Their text says so now.

## For the release notes

- `rasp ci import` reads `python -Ic`, arguments behind `--` and test runs beside an `echo`, and makes no task of a job that only sets up an environment.
- `rasp plan` and `rasp run` work in Cargo workspaces with a circle of dev dependencies.
- `rasp lint --no-fix --staged` works. A lint task changes files only when its arguments ask for it.
- `rasp deadcode <folder>` checks a folder that the workspace around it does not list.
- `rasp deploy --rollback` twice in a row goes back two releases.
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

READY 67ed0ee0df92ddae6304483daf2dca3492c0f9cf
