# Wake-ups of `rasp watch`

Branch `watch-wake-ups`, made from 7db6057026e10290a3e55492cd1956879a846ba8. `origin/main` then moved to 027838e27 (land-57). It differs from that commit by one test in `tests/watch/unix.rs`, so the commits were rebased onto it, without a conflict.

## Where work can wait, and what wakes the loop

The loop is `Session::follow` in `src/watch/mod.rs`. It sleeps in `next`: until the earliest of `unwritten_at` and `again_at` when `unwritten` or `again` holds something, and without a time limit otherwise. Everything that waits while it sleeps without a limit must therefore be announced by a message.

| Place | What waits there | What wakes the loop |
| --- | --- | --- |
| channel | events of the disk, `Fixed`, `Done`, `Stop` | the message itself |
| `waiting` | messages other than disk events that came while a batch settled | looked at before the channel, so the loop does not sleep |
| `pending` | checks for the next job | `start_job` runs right before each sleep. If a job is running, its `Done` wakes the loop and the job starts then |
| `running` | the job on its thread | `Fixed` after its writes, `Done` at its end. `Done` is also sent for a job that gave way |
| `restarts` | a job that gave way goes back into `pending` with one restart more | the same turn of the loop starts it again. After the last allowed restart it no longer gives way |
| `held` | events for files the running job may write, and lost events while it writes | `Fixed` and `Done` both release it |
| `again` | files that did not settle, and batches taken for an echo | the time `again_at` |
| `unwritten` | files put off by a git lock or by another program that has them open | the time `unwritten_at`, first after a short pause that doubles up to a limit. Nothing announces the end of a lock, so this is polled |
| `untold` | failures of a job's fixes | the `Done` that follows each `Fixed` |
| `own.unsettled` | what `settle` found: files for later, files to look at again, files given up | nothing by itself. `look_again_later` must move it to `unwritten` or `again` after every write (fault 1) |
| `job.late` | files whose linter took longer than the budget of the summary | part of `pending`, so `start_job` |
| `handover.rs`, list of files | the names a child gets, and the names it held back because another program writes them | read when the child ends, before the job says `Fixed`. The names become `unsettled.later` |
| daemon | whole-project questions | the daemon sweeps the tree at each request and never serves a request that writes, a list of paths or `--only`, so no work waits there |
| old session | everything above, when the project root moves | nothing, before fault 10. Now handed to the next session as `unwritten` |

## How it was proved

`src/watch/wake_ups.rs` (Linux, test only) runs the real `Session` with the child processes, the timers and the disk events replaced. The explorer replays a script (saves, equal saves, open files, files moved away and back, a git lock, broken tools) and tries every order in which the loop can hear of events, hear of lost events, hear of the job, let the job work, reach a timer, or have the next change happen in the middle of a fix, up to a number of departures from the plain order. At each rest it fails if the loop would sleep without a limit while work waits, if a file is not fixed, or if the findings are not those of the file.

- The test suite explores one departure for each script, with linters in time and late, and 400 random scripts with random orders. That takes about 20 seconds.
- `RASP_WATCH_TURNS` and `RASP_WATCH_SEEDS` make it go further. Run once here: two departures for each of the 23 scripts (25 minutes) and 9000 random scripts, both without a fault. The first run with two departures found fault 14.

It is a bounded exploration, not a proof for every length of script. It does not model the kernel's event queue, only that events arrive late, in any order, or are lost.

## Faults and their fixes

Each fix is a commit of its own. "Model" means that the scripts which that commit adds fail without it.

| # | Fault | Fix | Test that fails without the fix |
| --- | --- | --- | --- |
| 1 | A file waited for git and was put off again while the loop fixed it. It stayed in `own.unsettled`, and the loop slept without a limit. The exit code called such a watch finished | look at the unsettled files again right before the sleep, count them in `is_finished` | `a_file_that_has_to_wait_once_more_is_looked_at_later` |
| 2 | A Rust file that was put off, held open, or saved while its job fixed it got `lint --fix`, but never `check --fix` | the job also fixes texts that are not the watch's own by `check` | model, seven scripts with `b.rs`; `a_rust_file_is_fixed_by_every_check_once_git_is_done` |
| 3 | A file that was away when it was read after a fix was remembered as written by the watch, so it was not fixed when it came back | it waits in `unwritten` | `a_file_that_is_away_after_its_fix_is_looked_at_again` |
| 4 | A file that was moved away while a tool looked, and back before the watch looked, seemed untouched: its fix or its findings were lost | compare the whole stamp, with the time of the status change. Forget the text of a file that is gone after its fix, for systems without that time | `a_file_that_is_away_right_after_its_fix_is_checked_when_it_is_back`, `a_file_that_is_away_while_the_tool_looks_gets_another_round` |
| 5 | The third equal save within one fix was taken for the text the fix left | one more look after 250 ms | `a_text_that_comes_back_in_every_round_is_looked_at_once_more` |
| 6 | A fix that failed, or was given up, was not tried again at a save with the same text, though the message says "until the next save" | remember such files | model, two scripts with broken tools; `a_fix_that_failed_is_owed_until_it_works` |
| 7 | A folder was deleted and made again before the watch saw it. Files saved in the new one were checked and never fixed | a folder is known by its identity and the time it was made | `a_file_saved_in_a_folder_that_was_made_again_is_fixed` |
| 8 | A folder took the place of another by a move. The config of the old one stayed in use | reload the configs when a known folder is another one | `a_folder_that_takes_the_place_of_another_brings_its_own_config` |
| 9 | Ctrl-C during a check that runs at once gave the exit code of a finished watch | the stopped work goes back into `pending` | `a_check_that_was_stopped_is_not_finished` |
| 10 | The project root moved: all that waited in the old session was forgotten | `run` hands it to the next session | `a_file_that_waits_is_fixed_after_the_project_root_moved` |
| 11 | Each new file that had to wait put off the look at those that waited before, without end | keep the earlier of both times | `a_new_wait_does_not_put_off_an_earlier_one` |
| 12 | Lost events: a file changed within one tick of the clock was not read again, a new file was checked and not fixed | read every unsettled file, count files that are newer than the last look as saved | `a_fresh_file_is_read_again_when_events_were_lost`, `a_new_file_is_fixed_when_its_event_was_lost` |
| 13 | A new file counted as old when its event was handled more than a minute after the save (a long first check, a laptop that slept) | count from the last look | `a_file_that_was_saved_during_a_long_run_is_recent` |
| 14 | A job fixed a file that the loop itself had left alone. The same old text was saved again before the loop heard of the fix. It counted as unchanged, so it was checked and stayed unfixed. Found by the exploration with two departures | when the loop hears of the fixes, the tree forgets each text that is not the one the watch wrote | `a_text_that_is_saved_again_right_after_a_job_fixed_it_is_fixed_again` |

## Changed tests

No assertion was removed or weakened.

| Test | Before | Now |
| --- | --- | --- |
| `a_save_that_changes_nothing_is_not_a_run` | silence for a fixed time | also saves a second file. Its summary must be the next one, which proves that the equal save was handled and said nothing |
| `new_rights_or_a_new_time_are_not_a_save` | silence for a fixed time | the same with `c.js`, after the silence |
| `fixes_and_formatting_do_not_start_another_run` | read the file after a pause | waits until the file has its exact text, then asks for silence |
| `files_that_a_config_above_excludes_are_not_rewritten`, `a_file_that_a_fix_must_leave_alone_is_not_rewritten` | fixed waits | wait for the neighbour's text and for the message about the file |
| `a_file_that_holds_its_own_output_is_not_watched` | fixed wait | waits for the message about `out.log` |
| `a_file_that_is_gone_before_it_was_seen_has_no_findings` | next summary | waits for the summary that has the remaining finding |
| `a_config_in_a_folder_counts_for_the_files_below_it` | next summary | waits while linters are not finished |
| `a_file_that_is_no_longer_ignored_is_checked_and_not_rewritten` | 300 ms after writing the ignored file, one second before reading | no first wait, waits for the exact text, and also checks that the ignored file was left alone |
| `a_config_that_is_a_link_follows_its_target` | two seconds of silence | first waits for the finding of `z.py`, written after the file that must stay silent |

Waits that are left stand for real time, not for an order: tests of silence, bursts and echoes, the two seconds that an old time stamp needs, and folders that come back.

### A test that depended on time

`unix::a_file_that_a_run_saw_in_between_two_equal_saves_is_checked_again` failed often at 7db6057. When the event of the second save reached the loop before the job said `Done`, the job gave way and its finding was never shown, which is right, but the test waited for it. This branch does not touch that test: main changed it in land-57. The new version passed 18 of 18 single runs here.

## Decisions and limits

- A file that is rewritten with the same text in two rounds of one fix is looked at once more after 250 ms, and then taken as settled. A tool that keeps saving equal text exactly inside each fix for longer than that can still win. More looks would let such a tool keep the watch busy forever.
- A fix that failed is tried again at the next save, also one with the same text, as the message to the user says. It is not tried again without a save.
- A tool that rewrites its files on every run is followed at most three times (as before).
- Windows has no change time in its stamp, so a file that is moved away and back within one run, with the same text, time and identity, looks untouched there.
- A link whose target is missing and lies outside every watched folder is only noticed with the next event.
- Files that a job cannot read stay in the findings as not checked, and the next event for them wakes the loop.
- A panic on the job's thread ends the process, since the release build aborts. So a job cannot end without `Done`.

## Checks

Run on Linux with the last commit, unless a line says otherwise. Nothing was run on macOS or Windows.

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean. The Windows headers are missing here, so C code of dependencies that did not compile was replaced by empty objects. All Rust code was checked.
- `cargo test --workspace --no-fail-fast`: 8906 passed, 1 failed, 13 ignored, with `rg`, `ruff`, `oxlint`, `knip`, `vulture` and `prettier` in the versions of CI. The failure, `resolved_javascript_configs_match_prettier`, came from a wrong path to prettier in the setup here. It passes with the path that CI uses.
- As a user that is not root, before fault 14 was fixed: `tests/honest_files.rs` 26 passed, `tests/watch` 72 passed. The other 25 test files with a test that takes a permission away, and the unit tests of `rasp-write`, passed as well.
- `scripts/bench.py count --limit 3`, set up as in CI: the largest change is 1.3% for `lint warm`, which was 1.2% less in a count before, so it is noise. All others are within 0.3%.
- Each fix has a test that was run without the fix and failed. All 17 commits were built one by one, and the unit and model tests of `watch` passed at each.

FIX READY 145d85f70af72097391ab63816eb912bd6730272
