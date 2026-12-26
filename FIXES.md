# What agents and scripts read from rasp

The numbers are those of "Faults of the program that are left" in DOCS.md on `landnotes-true-docs`. "Before" was measured with a build of 63fe9a57b.

## 2. MCP: `dry_run` of `lint`, and unknown arguments

- Before: `lint` with `fix: true, dry_run: true` wrote the files. Every tool but `audit_fix` ignored an argument it does not know.
- After: `lint` and `spell` take `dry_run`. The answer has `dry_run`, the `diff` and in `fixed` the number of problems the fixes would solve; `diagnostics` is what is there now. No file is written. `dry_run: true` alone previews too. Every tool refuses an argument it does not know by its name and lists those it takes.
- How: `rasp-write`, through which every fixer writes, has a preview mode that keeps the new texts in memory. So the diff comes from the same code as the real fix.
- Next to it: `spell` ignored `dry_run` too. `i18n_missing` took a `limit` of 0, negative or as text without a word. `i18n_apply` dropped a translation for an unknown message without a word (now in `rejected`). An unknown locale was ignored. Prompts ignored unknown arguments.
- Tests: `tests/agents.rs` `mcp_lint_and_spell_preview_without_writing`, `a_tool_refuses_an_argument_it_does_not_know`, `a_prompt_refuses_an_argument_it_does_not_know`; `tests/i18n.rs` `mcp_i18n_tools_refuse_what_they_cannot_use`; `crates/rasp-write/tests/preview.rs`.

## 8. Fix counts of `rasp lint --fix`

- Before: `summary.fixesApplied` in JSON and `fixed` in MCP were always 0. The text report left the line out. ShellCheck counted edits, the other tools counted files.
- After: every report has the number of problems solved and the files. That covers ruff, oxlint, ShellCheck, sqruff, SwiftLint, ktlint, the Dart SDK, the built-in Dart rules, mago, RuboCop, the built-in Ruby rules and clippy. A fix that could not be written, was taken back or was only shown is not counted.
- Tests: `tests/lint_fix_counts.rs` (all), `tests/agents.rs` `mcp_lint_reports_and_fixes`.

## 9. Formats of `rasp lint`

- Before: `rdjson` and `azure` with a JavaScript file ended with 1 and "not a known format"; `agent` and `checkstyle` printed two reports when another linter had files; an unknown name gave a different error in every project.
- After: `json-lines`, `rdjson`, `azure`, `agent` and `checkstyle` give one report for every language, also with `-o`. It names the files that could not be checked. An unknown name is a usage error with exit code 2 that lists the formats. When ruff or oxlint is the only linter with files, its own formats print its own output as before.
- Next to it: `json-lines` printed real lines in a project with only Python, and one JSON document over many lines in every other project. It is one finding a line everywhere now. This changes what such a project printed, and `tests/cli/laws.rs` `lint_obeys_its_laws_for_every_pair_of_options` expected the document. That test now reads the lines and compares the same findings for the same options. A document has a summary and lines have none, so its check of the summary holds for `json` only.
- An unknown name differs from oxlint on purpose now. `bad_format` in `tests/oxlint_parity.rs` compared rasp with oxlint, which answers with exit code 1 and its own text. The brief asks for 2, so that test now checks rasp's exact text and code 2, and that oxlint still refuses the name. `DIVERGENCES.md` says why.
- Tests: `tests/lint_report_formats.rs` (all).

## 10. MCP: findings of `ci`

- Before: a failed built-in task had only its status, because it writes no log.
- After: a failed task has `diagnostics`, `omitted` and `failed` (tool, problem, message).
- Next to it: `rasp run --report gitlab=FILE` left out the tools that could not run, so the report of a failed run could be empty. They are in it now.
- Tests: `tests/agents.rs` `mcp_ci_gives_the_findings_of_a_failed_built_in_task`; `tests/pipelines.rs` `a_tool_that_could_not_run_is_in_the_gitlab_report`.

## 12. Names that do not exist

- Before: `rasp hooks run foo` exited with 0. `rasp run check --affected=nope` exited with 0 when check was cached.
- After: both exit with 2 and name the word. `rasp ci` and `rasp plan` refuse an unknown ref too. A hook that git knows and that is not set up still does nothing and exits with 0, because an installed script may call it.
- Tests: `tests/hooks.rs` `a_name_that_is_no_git_hook_is_refused`; `tests/pipelines.rs` `an_unknown_base_is_refused_also_when_the_task_is_cached`.

## Texts

- `plugin/skills/rasp-setup/SKILL.md` step 5: with a foreign script in `.git/hooks`, `rasp hooks install --force`. `tests/skills.rs` runs it and reads the kept script.
- `DIVERGENCES.md` on `.swiftformat`: `fmt --check` exits with 0 and names the files; only a strict run exits with 2.
- `crates/rasp-rustfmt/PARITY.md`: `rasp fmt` exits with 0 and a warning for a file that is not UTF-8; `--check` and a strict run exit with 2.
- Pages: the guides of `lint`, `hooks` and `mcp`, and the pages on local CI and monorepos.

## Decisions

- The preview of clippy shows the first round of its fixes and does not compile the crate with them, since cargo reads the disk. The schema and the page say so.
- To count, a file that a fixer changed is linted once more by ktlint, SwiftLint, sqruff and the built-in Dart rules. The run of ktlint happens beside the check that the fixed text still parses.
- `fixable` stays `false` in JSON for findings of tools that fix by themselves (ruff has it right; SwiftLint, sqruff, ktlint, mago, RuboCop, Dart, clippy and oxlint do not say it). To know it, rasp would have to run the fixer in a plain lint.
- `origin/main` holds #971 as one commit, so git sees conflicts with the commits of true-docs. bb9d24563 is the commit of true-docs that main equals but for `tests/watch/unix.rs`. The merge was made with it as the base, had no conflict and changed that one file.

## Checks

- The new and changed tests ran against a debug build of 63fe9a57b too, and fail there, except two in `tests/lint_fix_counts.rs`: `a_diff_of_ruff_counts_no_fix` and `a_fix_that_was_not_written_is_not_counted` keep the new count from counting too much, and 0 was the answer before as well. Not run there: `crates/rasp-write/tests/preview.rs`, whose functions do not exist there, and `tests/skills.rs`, which checks the text of the skills.
- `cargo test --workspace --no-fail-fast` ran once in full, before the merge of main and before the last changes to tests, skill texts and `DIVERGENCES.md`. No program code changed after it. 22 test files had failures. All 22 passed when run again:
  - 2 found real faults of this work: `skills` (a skill was too long, and a command in it had no test) and `oxlint_parity` `bad_format` (see 9). They are fixed.
  - `cli` expected the old `json-lines` (see 9).
  - `timing_footer` failed because another build replaced the binary during the test. `watch` failed in `a_file_that_a_run_saw_in_between_two_equal_saves_is_checked_again`, in the version of the test before main changed that file.
  - The other 17 needed a tool in the version that CI pins: knip, vulture, prettier, oxlint, ruff, ripgrep, Dart 3.14.4 and the RuboCop plugins.
- Tests about permissions ran again as a user that is not root: `honest_files` and 35 more files pass. In `rust_unchecked`, `rustup_installs_no_toolchain_unless_asked` fails there, because cargo of this machine lies in `/root`, which that user cannot read.
- `scripts/bench.py count` against 63fe9a57b: at most 0.1% more instructions for each command.
- `cargo fmt --all --check` and clippy (all targets, workspace, oxc crates) pass. The site builds. One of its 186 tests fails here, because it needs WebKit, which is not installed.
- The check for Windows passes with an empty stand-in for the C compiler, so no C code was compiled for Windows. Nothing ran on macOS or Windows.

FIX READY 773a93ce300bd1be26ecccb8d08eed426e9869bf
