# land-67: editors, agents and local CI

Base: `land-64` at f707c7a469b3516df7928c904c090b2a7d56e325, which holds #982 (`train-ci-parts` at 4773365a8).
`main` moved twice during the work: to 2a970346e, which is #982 as one commit with the same files as 4773365a8, and to 0f7815811, which is `land-64` as one commit (#1007) with the same files as f707c7a46. Both were compared with `git diff --quiet` and merged with the content of this branch kept (`-s ours`). So this branch holds all of `main` at 0f7815811.

## Branches

| Branch | Commit | State |
|---|---|---|
| `real-editors` | 091db69b9 | merged |
| `local-ci-real` | 6e46edd25 | merged |
| `agents-truthful` | 773a93ce3 | inside both |
| `pipeline-far` | b55c6c41f | merged; it came to origin without `wip-` before the last tests |
| `hostile-project` | 2fa5f84b8 | merged; it came to origin without `wip-` before the last tests |
| `windows-here` | 927c3a5e1 | merged; it came to origin without `wip-` before the last tests |

## Conflicts, and how both sides stay in force

- `src/agents/commands.rs` and `tests/agents.rs` (`mcp_lint_reports_and_fixes`): `lint` of the MCP server answers with `fixed`, the number of problems (agents-truthful), and with `files_fixed`, the number of files (land-64). Both, and `dry_run`, are required in the output schema. The test keeps the assertions of both sides.
- `site/src/data/guides/mcp.ts`: the sentence names both numbers.
- Three places merged without a conflict and were wrong:
  - `src/cli.rs` had `files_fixed` and `fixes_applied` twice in two literals.
  - `src/engine.rs` would have counted every fixed file twice, once with the list of land-64 and once with that of agents-truthful. `Outcome::add_fixed` now joins them: the files come from land-64 (a file with two names counts once), the problems from agents-truthful (they count for each name, as the report lists each finding once for each name). When a linter changed a file and did not say how many problems that solved, `fixesApplied` is `null`, as land-64 promises, and never a number that is too small. `rasp_write::take_fixed` tells the files by what they are, so that a second name cannot stand in for a file that nobody counted. New test: `crates/rasp-write/tests/tally.rs`.
  - `src/tools/mod.rs` counts the files and the problems of the fixes of the managed linters separately.
- `tests/lint_fix_report.rs` is stricter than on land-64: ruff and oxlint now say how many problems they fixed, so the test asks for that number instead of `null`, and for the text "fixed 2 problems in 2 files". New unit test: `the_number_of_fixes_is_told_only_when_every_linter_said_it`.
- `src/pipeline/cache.rs` (`pipeline-far` against `local-ci-real`): outputs are copied with their mode bits, and links and empty folders are written down (pipeline-far), and each copied file keeps the `~` at the end of its name, so that no tool that reads the whole project takes it for a source file (local-ci-real).
- `src/pipeline/step.rs` (`pipeline-far` against `agents-truthful`) did not compile: a base that git does not know is an error for `--affected` now, but the words in `args` of a step can also be folders. Such a word stands for itself in the key when git does not know it. A range such as `base..HEAD` is now resolved there too. Before, a moved `base` gave a wrong hit from the cache. `a_step_that_compares_with_a_branch_runs_again_when_the_branch_moves` now covers it.
- `hostile-project` merged without a conflict, but two things of the other branches needed its rules:
  - `crates/rasp-write/src/preview.rs`: a preview (`dry_run` of the agent tools) showed the diff of a file behind a link that leads out of the project, though a real run refuses it. The preview refuses it now too. The test in `crates/rasp-write/tests/preview.rs` covers it.
  - `src/lint_formats.rs`: the reports `agent` and `azure`, new for every language with agents-truthful, printed control characters of names and texts raw. They are shown as `\x1B` now. `names_and_texts_of_a_project_send_nothing_to_the_terminal` runs both formats too.
  - `src/ci/import/mod.rs` and `rasp plan`: `rasp ci import`, new with local-ci-real, printed the names of jobs, steps and actions raw, so a workflow could send commands to the terminal. The names, the notes and the diff show control characters as `\x1B` now, and `rasp plan` does too. The git calls of the import and of `resolve_base` go through the call that switches off the programs in the git settings. Tests: `an_imported_workflow_sends_nothing_to_the_terminal`, and `the_git_settings_of_a_project_start_no_program` runs `plan --affected` and `ci import --dry-run` too.
- `windows-here` merged without a conflict. Nothing in it touches what the other branches guarantee.

## Faults and fixes

1. macOS: `nobody_reads` asked `poll` for no event at all, and macOS then never reports a reader that is gone. It asks for `HUP` now. This is the only call of `poll` in `src` and `crates`.
2. A client that closed its end of the answers and still sent something ended the loop of `rasp mcp` with an error (a broken pipe), and the server then waited for the running tasks until their end. Every way out of the loop now ends the tasks first. New test: `a_client_that_reads_no_answer_any_more_leaves_no_task_running`. It fails without the fix.
3. A tool call whose thread could not start, or that panicked, stayed in the list of running calls. The server would have waited for it for ever once the client was gone. It leaves the list in every case now (`Listed`).
4. `rasp mcp` that got SIGTERM waited 3 seconds for its `rasp ci` and then killed it. For a task from an imported workflow that `rasp ci` itself waits 3 seconds before it kills what is left, so with a task that ignores the signal it was a race who came first, and the task stayed when the outer one won. The outer one now waits 5 seconds, the same as for a cancelled call. New test: `a_server_that_is_ended_leaves_no_task_running_that_ignores_the_signal`, for a plain task and for one of a workflow. The race is won most of the time without the fix, as the inner one begins some milliseconds earlier.
5. `rasp ci` that was ended by a signal left two empty files in the temporary folder for each task that ran, and `rasp mcp` left the folder with its report, also after each cancelled call. They are removed now (`Leftover`). Found because 30 rounds of the tests left 450 of them. The tests about tasks that stay behind now also look into the temporary folder.
6. `i18n_apply` compared each translation with each message. It looks them up now.
7. Together the branches needed 3.1% more instructions for `lint warm` and for `python lint warm`, over the limit of 3%, though each branch alone stayed below it. Two causes, both from `hostile-project`, are cheaper now and do the same:
   - Every script over 20,000 bytes was read a second time to find its depth. `most_levels` in `src/fmt/depth.rs` first counts the characters and words that can add a level. Only a script where that count is over the limit is read in full. `a_script_is_never_deeper_than_its_estimate` compares both for 20,000 made-up scripts, `a_script_deeper_than_the_limit_is_found` checks each way to nest.
   - The look for control characters in each finding is paid for by not copying the text of a finding when there are no colours (`Style::dimmed`).
8. sqruff: a fix that was fine was thrown away when only the count of the solved problems failed. The count is left at its least value now.

## Known limits

- `rasp mcp` that is killed with SIGKILL takes its `rasp ci` with it on Linux, but the command of a plain task goes on to its end. `rasp ci` that gets a signal alone behaves the same way, on land-64 too (`real-editors` reports it as a known limit).
- On Windows a client that is gone is noticed when its input ends, not when it stops to read.
- macOS could not be run here. The new call of `poll` follows the measurement on a real Mac that the task names.
- A cached output is stored with one more character in its name. A file whose name already has 255 bytes cannot be stored, so its task runs every time, which is correct but slow.
