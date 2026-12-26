# land-67: editors, agents and local CI

Base: `land-64` at f707c7a469b3516df7928c904c090b2a7d56e325, which holds #982 (`train-ci-parts` at 4773365a8).

## Branches

| Branch | Commit | State |
|---|---|---|
| `real-editors` | 091db69b9 | merged |
| `local-ci-real` | 6e46edd25 | merged |
| `agents-truthful` | 773a93ce3 | inside both |

## Conflicts, and how both sides stay in force

- `src/agents/commands.rs` and `tests/agents.rs` (`mcp_lint_reports_and_fixes`): `lint` of the MCP server answers with `fixed`, the number of problems (agents-truthful), and with `files_fixed`, the number of files (land-64). Both, and `dry_run`, are required in the output schema. The test keeps the assertions of both sides.
- `site/src/data/guides/mcp.ts`: the sentence names both numbers.
- Three places merged without a conflict and were wrong:
  - `src/cli.rs` had `files_fixed` and `fixes_applied` twice in two literals.
  - `src/engine.rs` would have counted every fixed file twice, once with the list of land-64 and once with that of agents-truthful. `Outcome::add_fixed` now joins them: the files come from land-64 (a linked file counts once), the problems from agents-truthful. When one linter changed a file and did not say how many problems that solved, `fixesApplied` is `null`, as land-64 promises, and never a number that is too small.
  - `src/tools/mod.rs` counts the files and the problems of the fixes of the managed linters separately.
- `tests/lint_fix_report.rs` is stricter than on land-64: ruff and oxlint now say how many problems they fixed, so the test asks for `2` and `1` instead of `null`, and for the text "fixed 2 problems in 2 files". New unit test: `the_number_of_fixes_is_told_only_when_every_linter_said_it`.

## Faults and fixes

1. macOS: `nobody_reads` asked `poll` for no event at all, and macOS then never reports a reader that is gone. It asks for `HUP` now. This is the only call of `poll` in `src` and `crates`.
2. A client that closed its end of the answers and still sent something ended the loop of `rasp mcp` with an error (a broken pipe), and the server then waited for the running tasks until their end. Every way out of the loop now ends the tasks first. New test: `a_client_that_reads_no_answer_any_more_leaves_no_task_running`. It fails without the fix.
3. A tool call whose thread could not start, or that panicked, stayed in the list of running calls. The server would have waited for it for ever once the client was gone. It leaves the list in every case now (`Listed`).
4. `rasp mcp` that got SIGTERM waited 3 seconds for its `rasp ci` and then killed it. That `rasp ci` itself waits 3 seconds for its tasks before it kills them, so with a task that ignores the signal it was a race who came first, and the task stayed when the outer one won. The outer one now waits 5 seconds, the same as for a cancelled call. New test: `a_server_that_is_ended_leaves_no_task_running_that_ignores_the_signal`. On an idle machine it also passed before, because the inner one began some milliseconds earlier.
5. `i18n_apply` compared each translation with each message. It looks them up now.
6. sqruff: a fix that was fine was thrown away when only the count of the solved problems failed. The count is left at its least value now.

## Known limits

- On Windows a client that is gone is noticed when its input ends, not when it stops to read.
- macOS could not be run here. The new call of `poll` follows the measurement on a real Mac that the task names.
- A cached output is stored with one more character in its name. A file whose name already has 255 bytes cannot be stored, so its task runs every time, which is correct but slow.
