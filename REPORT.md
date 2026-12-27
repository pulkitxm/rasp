# land-65: unread configs, refused resources, and rasp watch (T65)

The file `REPORT.md` of `main` is the evaluation report. This one stands in its place only on this branch. Whoever lands the branch puts the other one back: `git checkout origin/main -- REPORT.md`.

## What is in it

In the order of the merges, each as one merge commit:

1. `land-64` f707c7a46: land-59 on top of #982 (`train-ci-parts` 4773365a8)
2. `unread-configs` 8c77a897b (#986)
3. `refused-resources` b54f7ea94 (#987)
4. `watch-wake-ups` 145d85f70 (#988)
5. `watch-late-events` 103d40e1c
6. `main` 2a970346e (#982) and later 0f7815811 (#1007), two squash commits (ca7944cbe follows below). The first has exactly the content of `train-ci-parts` 4773365a8, the second exactly that of `land-64` f707c7a46 (same tree). Both were in here already, so these merges change no file.
7. `cache-honest` 259c9552c. Its base f9594ca8e reached main with #982, so the merge took f9594ca8e as the common base: only the 16 commits of the branch count, and 6 files conflicted.
8. `rare-failures` 1a38d585a (only tests)
9. `main` ca7944cbe (#1017). Three files conflicted: `src/deadcode/python/mod.rs`, `src/hooks/run.rs`, `src/workspaces/mod.rs`. The new code of #1017 follows the rules below too: its walk past installed packages is the common walk, the scripts that a hook runs in parts start their readers through `child::beside`, and the look for LFS pointers waits for a free file.
10. `main` 6d9502287 (#1034). Seventeen files conflicted. The large one is `src/pipeline`: #1034 gave a task more inputs (files behind links, inputs that are named in full or lie above the folder, the configs and tools around a built-in step, the whole project for a step of a package), while this branch watches what a task reads while it runs. Both hold together: every new kind of input is in the key of #1034 and in the watch of this branch (fault 14). The three waits of `tests/watch/main.rs` are those of #1034, which check at least as much as ours did. Files, folders and walks that #1034 reads (`src/pipeline`, `src/workspaces`, `src/ci/import`, `src/hooks/install.rs`, `src/tools/golang.rs`, `src/tools/rubocop`) go through the functions of the next section.
11. `main` 9266c924f (#1046). Three files conflicted: `src/deadcode/js/{fix,mod}.rs`, `src/tools/php.rs`. The dead code search of #1046 now walks through `files_below` and `skipped::walked`, so workflows, actions and tsconfig files that it reads in addition are waited for and named; a file that a tsconfig extends is named too when it cannot be read (`base.json` and `.github/actions/a/action.yml` are new cases of `tests/unreadable_configs.rs`). The rule of #1046 that a PHP fix must fit the oldest PHP of the project took a `composer.json` that cannot be read for "no limit". Such a project gets only fixes that every PHP reads (`no_fix_needs_a_newer_php_while_the_manifest_cannot_be_read`, fails without it).
12. `main` 4678f0d3a (#1051). Nine files conflicted. What #1051 reads and walks in addition goes through the common functions: the walks of `audit web`, `env`, `schema validate` and the pipelines (`skipped::walked_with`, which hands every error to the caller, so that a folder left out by a pattern stays unnamed as #1051 wants), the headings behind links, and the search for names before `deadcode --fix` removes a file (`survey::files_below_with`, asks for threads first and waits for files). Found on the way, each with a test that fails without the change:
    - `.raspignore` and `rasp.toml` below or above a task with a built-in step are in its key since #1051; they are watched while it runs now (`settings_below_a_task_with_inputs_that_were_others_during_a_step_are_forgotten`).
    - `rasp deadcode --fix` took a git that could not be started for "nothing is tracked" and removed files that a tracked script may name (`nothing_is_removed_while_git_cannot_tell_what_it_tracks`).
    - `rasp hooks migrate --remove-sources` removed the helpers of a script that it could not read (`hooks_migrate_keeps_every_helper_while_one_cannot_be_read`, checks something only as a normal user).
13. `main` 264a1e07d (#1056). Three files conflicted: `src/deadcode/js/mod.rs`, `src/fmt/mod.rs`, `src/tools/mirror.rs`. What it reads in addition follows the rules below: the new crate `rasp-shell` waits for a free file when it reads `.editorconfig`, the search for Terraform modules and unused locals, the shell scripts in Makefiles, Markdown and `package.json`, and the older `.proto` files that `against` names read, list and walk through the common functions. New cases in `tests/unreadable_configs.rs`: `.editorconfig` for a shell script, `Makefile`, `variables.tf`. Found on the way: fault 19.
14. `steady-tests` 1755eb7d7 (only tests, no conflict)
15. The fixes of this session, named under "Faults".

## One rule and one place for each kind of waiting

| What rasp waits for | Rule | Place |
|---|---|---|
| a free file number | wait up to the shared patience and read again; then name the file and end with 2 | `crates/rasp-write/src/free.rs` |
| a file that was replaced at that moment (ESTALE) | read again at once | `crates/rasp-write/src/unread.rs`, `although_replaced` |
| a read of a file | the check for memory, then the retry after a replacement, then the wait for a free number, in one function | `crates/rasp-write/src/held.rs`, `from_disk` |
| threads | ask before threads start; with too few, work on the thread that is there, or name the cause and end with 2. Whoever starts helpers asks whether those find a pool (`other_threads_have_workers`) | `crates/rasp-write/src/spare.rs`, `workers.rs` |
| memory | check the space before a file is read or a pool starts | `crates/rasp-write/src/address_space.rs` |
| a walk | the copy of `ignore` in `rasp-grep` waits at the file, names what it could not read, and goes on when a thread is refused | `crates/rasp-grep/src/ignore` |

Both `unread-configs` and `refused-resources` had their own answer for the same reads and walks. What was joined:

- `from_disk` holds what both sides had put around a read. `crate::engine::read_text` and `read_whole` use the same checks.
- `src/survey.rs::files_below` is the one walk over many threads for `deadcode`, `i18n` and the survey. It asks for threads first (refused-resources), names what it cannot read (unread-configs), and falls back to a walk on one thread.
- The walk of `rasp-oxlint` names refusals by the function that names every other unread file. Its own list of paths and errors is gone.
- The check whether a named folder is ignored (`rasp-oxc-config`) and the one for a single file ask the same matcher, `Matcher` in `crates/rasp-grep/src/ignore/unread.rs`, which reads each list once.
- What `cache-honest` added to the pipelines, to the notes of files that rasp takes away and to the look at a folder reads through the same functions. `rasp.toml` that cannot be read while its text becomes part of the key of a task is named now, before it counted as empty.
- `src/watch` read files, folders, git's link and the lists for its children without the wait. It uses the same functions now (fault 3 below).
- The search for notes of unconfirmed fixes (`src/tools/rust/unconfirmed.rs`, from land-59) lists its folder as every other optional folder is listed.

## rasp watch: two answers to the same doubts

`watch-wake-ups` and `watch-late-events` both follow what the loop may have missed, each with sets and counters of its own. There is one mechanism now:

- **One kind of doubt.** Whatever may have been read at the wrong moment (the same text saved again, a name that came and went, a folder that moved away and back, a folder that moved in from elsewhere, lost events) is in `Delta.unseen`, or puts the whole project in doubt.
- **One limit.** `Looks` in `src/watch/mod.rs`: three looks at a path, then a last look one second after the path was left alone. A look that changed the findings starts the count again, at most 20 times. This holds for the look at everything too, which before had a counter of its own.
- **One sleep.** `wakes_at` is the earliest of all times at which something waits, the last look included. `is_finished`, which decides the exit code after Ctrl-C, counts the same things.
- **One rule for "was this file saved?"** in `foreign`: changed and not moved, or new, young and told of as saved; plus what an earlier fix still owes. The simulator of each side checks the rules of both.
- The explorer of `watch-wake-ups` got two more steps: the last look, and messages that wait.

## Faults found and repaired here

1. **A forgotten text wiped what was known of its file** (merge of the two watch branches). After a lost event `rasp watch` forgot the text of a file and with it the file itself, so a folder that had moved was not seen as moved. `Known.is_forgotten`; `a_text_that_was_forgotten_is_new_and_its_file_is_still_known`.
2. The folder of the notes of unconfirmed Rust fixes was listed without the wait and without a name when it could not be read. It is listed as every other optional folder.
3. **`rasp watch` never fixed a file that was saved while no more files could be opened.** It counted as read, checked and unchanged. All reads of `src/watch` wait now. `a_file_that_is_saved_while_no_file_can_be_opened_is_fixed` (fails without the change).
4. **`rasp fmt` ended with an abort when a tool had to be downloaded and no thread could start.** ureq looks up the host on a thread and panics when it is refused. All five network agents of rasp have one resolver of their own (`src/schema/resolve.rs`): on a thread with the time limit, else on the thread that is there. `a_tool_that_must_be_downloaded_is_named_when_no_thread_can_look_for_its_host` (fails without the change).
5. **`rasp fmt` panicked when RuboCop was installed and no thread could start**: the question which RuboCop formats a file ran on the shared pool before any pool existed. `ruby_is_formatted_without_other_threads_when_rubocop_is_installed` (fails without the change).
6. **A formatter panicked on a helper thread when the shared pool could not start** ("the formatter panicked", seen for Java with 8 to 12 processes). `has_workers` answered for the pool of the asking thread, not for a thread it starts. `other_threads_have_workers`, asked in `run_bounded`, `largest_first` and the batches of `rasp fmt`; `crates/rasp-write/tests/workers.rs`.
7. **Naming many folders to the linter became 30% slower** through `unread-configs`: 1,500 folders with a `.gitignore` of 3,000 lines took 17.9 s instead of 13.4 s, because every folder read and parsed the lists again. `a_matcher_reads_every_list_once`.
8. **`rasp.toml` that cannot be read counted as empty in the key of a pipeline task** (merge with cache-honest). It is named now.
9. **Clippy failed for Windows** with eight errors in the stand-ins that cache-honest has for the listener of Linux (`src/cache/quiet.rs`, `src/pipeline/scene.rs`). `scripts/clippy-elsewhere.py` is clean for Windows and macOS now.
10. **A build without default features did not compile** (`cache-honest` calls `may_choose_sql_dialect`, which existed only with `sql`), and then three tests of `watch-wake-ups` failed in it, because rasp neither lints nor formats their `a.js` without `js`. CI runs this build (`cargo nextest run --no-default-features --bin rasp`); #988 had not got that far. The function has an answer without `sql` now. The explorer of the wake-ups uses `a.sh` where `js` is missing, so its scripts test something there too; two tests need a language that rasp fixes inside the loop, which only `js` has, and are bound to that feature. In the normal build nothing changed. 1,142 of 1,142 pass.
11. **`rasp schema validate`, `rasp workspaces`, `rasp audit web`, `rasp i18n merge`, `rasp env`, `rasp ci import` and the inputs and outputs of pipeline tasks lost files without a word** when few files could be open or a folder was closed (also on main; the report of `rare-failures` had named two of these walks). With 9 open files and folders 7 deep `rasp schema validate` said "no file was checked" and ended with 0, where 60 errors were. They used the plain `ignore` crate and dropped its errors. All of them use the one walk now: it waits; a folder that stays unread is named, and `schema validate` and `audit web` end with 2 for it, as `check` and `lint` do. The search for workspaces and the inputs of a task end with the reason when the wait did not help; closed folders stay without a word there, as before. A cached output can no longer be stored in part, and `i18n merge` writes nothing while one of its folders cannot be read; before, the words in it were missing in the merged file.
12. **The walk on one thread kept up to ten folders open itself**, so it could wait for itself until the time was up. After a refusal it goes on with one open folder.
13. **`rasp fmt . sub` left Python files unformatted when no thread could start** ("cannot start the threads that look for files", exit 2), and `rasp fmt .` did the same on a busy machine. rasp hands its list of files to the Python side only for one folder and only while the list is younger than 200 ms; else that side walks itself, and it gave up without threads. With one thread that walk starts none, so it runs on the thread that is there now, as every other walk does. `a_folder_is_formatted_without_other_threads` names two folders as well (fails without the change).

14. **What #1034 added to the inputs of a task was not watched while the task ran** (merge with cache-honest). A file behind a linked folder, a file above the folder of the task, a config above a package or a file of another package that a built-in step reads could be another one during the run and be put back, and the answer was kept. All of them are watched now; `a_file_behind_a_link_or_above_the_folder_that_was_another_during_a_task_is_forgotten`, `a_config_above_a_package_that_was_another_during_a_step_is_forgotten`, and for the other direction `a_task_may_write_a_file_once_that_has_two_names`.
15. **`rasp ci import` took a copy out of a folder that it could not list for harmless** (`cp -r fixtures/. .`, from #1034). It is left out now, as every other command that may write over tracked files. `a_copy_out_of_a_folder_that_cannot_be_listed_is_left_out` (checks something only as a normal user).

16. **`rasp fmt` of an MDX file could die of a segmentation fault** (in `src/fmt/mdx.rs`, the same on `main`; seen once, see the list of failures). Rasp reads MDX on a thread of its own and dropped the handle of that thread right after the answer had come, so exactly while the thread was ending. `pthread_detach` of glibc 2.39 looks at a thread that ends and then frees it, and if the thread was faster its memory is gone: MDX threads have large stacks, which are given back at once. A thread whose answer is there is joined now. The two other places with the same order, the lookup of a host (`src/schema/resolve.rs`, new in this batch) and the end of `Heard` in `src/child.rs`, do the same. `an_answer_comes_once_its_thread_has_ended` (fails without the change).

17. **`rasp run` and `rasp plan` needed 9.5% more instructions than `main`**, shown by the lines that #1046 added to `scripts/bench.py count`. Since `cache-honest`, every file of the project was matched against the inputs of a task twice, once for the files that may choose an SQL dialect and once for the inputs, and the name of the file was taken out of its path twice more. Both happen once now; the key and the watched files are the same.

18. **On the first run in a project, rasp could take the folder that it makes for its own cache for a change by somebody else**, and then kept no answer of the Python linter or of a formatter for text on stdin. No answer was wrong, but the next run did the work again. The rule of `cache-honest` is right: an answer counts only if no name came or went where a config may lie, and since file times are coarse, up to 16 ms before the start count too. It did not know rasp's own folder. rasp notes the folders that it makes for its caches (`rasp_write::create_folders`) and asks for them in the one place that judges such changes. A change by somebody else before, after or in the same moment still counts: `a_folder_that_we_made_right_before_the_look_explains_a_change`, `a_folder_that_we_made_beside_a_missing_config_is_no_doubt`.

19. **A `lint` step of a pipeline did not watch the older `.proto` files that `[lint.protobuf] against = "../old"` names** (merge of #1056 with `cache-honest`). They are in the key of the task, but if they were others only while the step ran, "passed" was stored and given again for files that fail. `the_files_that_a_lint_step_compares_with_are_watched` (fails without the fix).

20. **`rasp audit web` named a closed folder that `[audit.web.static] exclude` leaves out**, and ended with 2 (merge of #1051 with `unread-configs`; seen only as a normal user). The search for the pages of a folder asks the same patterns now before it names one. `tests/audit.rs::a_page_or_a_folder_that_cannot_be_read_is_named`.

21. **With a file and a symlink to it, the number of fixes depended on the moment** (the same on `main`). `rasp lint --fix` counts the problems of a file for each of its names, as `fixable` does before. If the file was written before its other name was read, that name had nothing left to fix: 1 instead of 2, in 8 of 200 runs for Python and 1 of 200 for JavaScript on a busy machine, always with one thread. `rasp fmt` of Python files said "1 file reformatted, 1 file left unchanged" in the same way. The text of the file was always right. Hard links already waited until every name was read. Files that a run sees under several names wait too now (`rasp_write::Twins`), and are written one after the other, by the same code that joins two fixes of one file. `a_link_is_read_before_its_file_is_fixed_even_when_one_thread_does_both` (fails without the fix each time), `a_file_and_a_symlink_to_it_wait_for_each_other_and_are_written_in_turn`. 300 of 300 on a busy machine for each language.

22. **`rasp watch` could keep findings that were already out of date from its first look** (the same on `main` since #1034, found when the schedules of `watch-late-events` ran again on the merged code: 6 of 5,000). A file that is made during the first check is checked, and with `--fix` fixed, before the first summary, so that the summary is complete. But the answer of the first check was put down after that and won over the newer one: a finding stayed although the file was fixed, or a new one was missing, until the next save. The older answer is put down first now. `what_a_later_look_found_in_a_new_file_outlives_the_answer_of_the_first` (fails without the fix), the same 5,000 schedules and 20,000 others: none fails. (Run at most a few thousand in one process: the test makes a project for each, `rasp::keep` remembers every project root of a process, and that slows down only this test.)

Tests for 11 and 12: `deep_folders_are_searched_in_full_when_few_files_may_be_open`, `a_closed_folder_is_named_by_the_schema_check_and_the_audit_of_a_folder` and `translations_are_not_merged_while_one_of_their_folders_is_closed` (they fail without the fixes).

## Guarantees of the reports, and how each was checked again

| Report | Guarantee | Checked with |
|---|---|---|
| UNREAD.md | a config without permission, with an I/O error or missing: named, exit 2, or an answer; no file is rewritten meanwhile; the wait for a free file | `tests/unreadable_configs.rs` (48 configs) as root and as a normal user, `tests/few_open_files.rs`; a sweep of 28 commands with 8 to 80 open files |
| UNREAD.md with CACHE.md | an answer given while a config was closed is never stored and repeated | 13 configs closed for `lint`, `fmt --check`, `spell` and `check` as a normal user, then opened and run with the same cache: 52 of 52 equal to a run with an empty cache |
| REFUSED.md | no abort, panic, hang or silent wrong answer without threads or memory | `tests/refused_threads.rs`; sweeps with the release build over 28 commands: `ulimit -v` 112 to 352 MiB, `ulimit -u` 3 to 29 as a normal user, a stack that no thread can get, `ulimit -n` |
| WATCH.md (both) | no work stays behind when the loop sleeps; late, merged and lost events end in what fresh runs find | `tests/watch`, the explorer and the simulator, see "Checks" |
| CACHE.md | no result is kept when an input was another one for a while | `tests/cache_honest`, `tests/ci_record.rs`, `tests/ci.rs`, units of `src/cache` and `src/pipeline` |
| RARE.md | the four finds stay repaired | `no_command_loses_a_file_when_few_files_may_be_open` (with two paths), `heredocs_without_an_end_are_read_quickly`, `a_project_moved_away_and_replaced_is_not_answered_for_the_old_one`, `an_editor_that_saves_all_the_time_never_loses_its_last_text`, 30 times idle and 30 times busy |
| land-59, land-64 | killed Rust fixes, truthful counts, configs followed | `tests/rust_killed_fix.rs`, `tests/lint_fix_report.rs` and the whole workspace |

What the sweeps show besides right answers and named refusals: with 112 MiB no command starts (nor does `rasp --version` of main); `files -x`, `run` and `ci` with 8 to 12 open files end with 1 and the reason, as on main; with 25 processes the separate program `mago` panics, which rasp reports with exit 2 and an untouched file.

## Test names

The names of all tests of `main`, `land-64`, `unread-configs`, `refused-resources`, `watch-wake-ups`, `watch-late-events`, `cache-honest`, `rare-failures` and `steady-tests` were compared with this branch: none is missing, none is newly ignored (12,017 here, 11,875 on `main`; `test_only_fmt_rust_counts_the_programs_that_rasp_starts` of the branches got another name on `main` itself with #1046, and `main` itself took out these with #1056, which made formatting of shell scripts a part of rasp: `a_batch_that_fails_is_split_until_the_file_is_found`, `a_batched_java_format_past_the_time_limit_fails_its_files`, `a_shfmt_that_stops_on_the_second_try_is_a_failure`, `shell_and_java_formatter_settings_reach_shfmt_and_google_java_format`). One has another name, because it demands more now: `a_named_python_file_stays_as_it_is_when_no_thread_can_look_for_it` of `refused-resources` expected exit 2 and an untouched file; as `a_named_python_file_is_formatted_when_no_thread_can_look_for_it` it expects exit 0 and the formatted file (fault 13). The bodies were compared as well. The ones that differ from every side were changed because a function got another name or signature in the merge, and check at least what they checked before.

## Every test that ever failed, and why

- `a_file_that_waits_is_fixed_after_the_project_root_moved`: fault 1.
- `a_file_that_was_saved_during_a_long_run_is_recent`: its set-up lacked a field that the other side had added (`opened`).
- The new tests of the faults 3 to 7, 11 and 12, before their fixes, as intended.
- `a_pool_of_its_own_does_not_hide_that_other_threads_have_no_workers` (new here): it took memory away while the thread of its own pool was still starting, so the thread could not set up its signal stack. It waits for that thread now. 300 of 300 idle, 300 of 300 busy after that.
- `a_refused_thread_is_named_by_a_daemon_and_by_what_asks_it` (from refused-resources): once in the busy rounds. When the daemon first looks at files that are younger than 200 ms, it names them as "maybe changed" to every caller until it looks again, and the caller checks them itself. That is right, but this test forbids the caller its threads. With files made young on purpose it failed 2 of 112 times. The test waited 2.2 s after the daemon's first look, now it waits before it: 80 of 80 on busy cores. No check was changed.
- Known on main, not from here: `startup.rs::the_fast_commands_do_not_load_the_formatters_and_the_linters` can fail right after a build on a busy machine.
- `a_folder_is_formatted_without_other_threads` (from refused-resources): once in the busy rounds. A real fault of rasp, number 13.
- `tests/whole_run_memory.rs`, 9 to 15 of its 30 tests, only with a `TMPDIR` of its own that has no sticky bit: `cache-honest` keeps no answer when a folder above the project got other names during the run, unless that is the shared temporary folder. The tests clear the environment and so hid `TMPDIR` from rasp. That rule is right (with `TMPDIR` set, rasp remembers 8 of 8 runs there, without it none), so the tests pass `TMPDIR` on now. 30 of 30 tests as root and as a normal user.
- 39 tests of `crates/rasp-infra` as a normal user: their folders in `target/tmp` belonged to root from the run before. 39 of 39 once the folders belonged to that user.
- `tests/fmt_mdx.rs::jsx_that_reads_differently_once_formatted_stays_as_written` (from main): once in a run of the whole workspace next to a build. A real fault of rasp, number 16, older than this batch. The kernel named the instruction: `pthread_detach` in glibc, on another thread than the one it was about. 960,000 answers of a small program with the same order did not show it again, so it is very rare; the new test does not depend on luck.
- `fmt::mdx::tests::an_answer_comes_once_its_thread_has_ended` (new here) never ended in the first complete run: its second half let the thread panic. That thread stays parked inside the panic hook on purpose, and the test harness waits for the hook at its end. That half is gone; `a_file_that_crashes_the_mdx_parser_is_left_alone` checks the same case on the program. The program itself cannot wait like this: the Python side, the only other one with a hook, sets it before a file is formatted (72 runs of `check`, `fmt` and `lint` over such a file and a Python file, none hung).
- `lint_python_recall::an_unchanged_file_is_checked_only_once` (from main): once in a complete run, then 3 of 420 times with twelve copies at a time. Fault 18. 0 of 420 after the fix.
- `fmt_stable::later_passes_over_text_on_stdin_are_cached` (from main): 15 of 40 after the merge of #1056, which made its stand-in for a formatter an `rubocop`. Two causes. Fault 18 is one. The other is the test: its stand-in made its list of runs beside the project during the first run, a new name that rasp rightly does not trust. The list is there from the start now. 0 of 60 idle and 0 of 420 with twelve copies at a time after that.
- Four tests of `tests/cache_honest/formatters.rs` and `refused_threads::a_tool_that_must_be_downloaded_is_named_when_no_thread_can_look_for_its_host`: they used `shfmt`, which #1056 replaced by code of rasp. They ask the same of `ktlint` now, which is still a program.
- `lint_scripts_in_other_files::starts::a_pipe_in_the_place_of_the_npm_settings_holds_nothing_up` (from main): a mistake of this merge, which read an `.npmrc` without asking first whether it is a file. It asks again.
- `lint_fix_report::a_fixed_file_with_a_link_to_it_counts_once` (from main): once in 21 busy rounds. Fault 21, in code that is the same on `main`.
- `audit::a_page_or_a_folder_that_cannot_be_read_is_named` (from main), only as a normal user: fault 20.
- A run of the rounds was broken off once because a build removed the test program under it ("No such file"); its 17 complete rounds count.

## Checks

On the final code, with `main` 264a1e07d, on Linux with 4 cores:

| Check | Result |
|---|---|
| `cargo nextest run --workspace` as CI runs it, as a normal user, so that `honest_files` and all other tests that take a permission away check something | 9,931 of 9,931 on the final code |
| the same as root | 9,930 of 9,930 before fault 22 was repaired; `src/watch/mod.rs` and its test are the only difference |
| new and changed tests, and all that ever failed here, 30 rounds on idle cores | 30 of 30 clean, 235 tests each. After the faults 21 and 22 were repaired, the tests of what they touch once more: 30 of 30 clean, 61 tests each |
| the same on busy cores (8 loops on 4 cores) | 21 rounds of the 235 tests, of which one showed fault 21, then @LB@ |
| 4,000 random scripts for the explorer of the wake-ups, 25,000 random schedules of late events | no work left behind, no finding out of date (fault 22 repaired first) |
| `cargo fmt --all --check`, both clippy commands of CI, `cargo clippy --all-targets -- -D warnings` | clean |
| `scripts/clippy-elsewhere.py` (Windows and macOS), `cargo check --all-targets --target x86_64-pc-windows-msvc` | clean |
| `cargo nextest run --locked --no-default-features --bin rasp` | 1,188 of 1,188 |
| Names of the tests against all sides | none missing but those that `main` itself took out or renamed, see "Test names" |
| Site build | done, 262 pages |

Earlier states of this branch, with `main` ca7944cbe, 6d9502287, 9266c924f and 4678f0d3a, went through the same checks. The faults that they showed are above.

Instructions against `main` 264a1e07d, `scripts/bench.py count --limit 3`, both built in the same way:

    command                     base            head   change
    start                    2145469         2145245    -0.0%
    check cold              40244892        40284333    +0.1%
    check warm              20714383        20711617    -0.0%
    fmt cold               363848482       367792215    +1.1%
    fmt warm                35045685        35782813    +2.1%
    fmt rust                33524043        33735863    +0.6%
    lint cold              178415534       179735384    +0.7%
    lint warm               58496425        58399624    -0.2%
    spell cold             309370869       309479636    +0.0%
    spell warm             209038578       209112471    +0.0%
    grep                    12141690        12141010    -0.0%
    files                   14459342        14467871    +0.1%
    loc                     22263250        22385039    +0.5%
    lint                   155886345       154773545    -0.7%
    lint one                 4386249         4397605    +0.3%
    long line              158700478       158481603    -0.1%
    python lint cold       578505323       579989988    +0.3%
    python lint warm        20332940        20336625    +0.0%
    python fmt cold        710005980       710848115    +0.1%
    python fmt warm         15889946        15900855    +0.1%
    deadcode js            110614100       109945814    -0.6%
    deadcode python        112229983       111292802    -0.8%
    audit web               15999263        16023851    +0.2%
    i18n check              92451058        91569463    -1.0%
    schema check            31326126        30321429    -3.2%
    run warm                45858489        46910231    +2.3%
    plan                    45758649        46814559    +2.3%
    ci import               58461557        58571589    +0.2%
    doctor                  49973411        49924348    -0.1%
    watch                  374403523       378560195    +1.1%
    binary bytes           166347928       167005224    +0.4%

## Limits that stay

These come with the branches, their reports explain them:

- A pipeline task that itself creates and deletes a file that its inputs match, and that git does not ignore, is not cached any more. rasp names the file; a line in `.gitignore` or a `!pattern` solves it. `rasp ci --record` refuses in the same way.
- Without file events (macOS, Windows, inotify refused) only times tell that a file was another one for a while.
- `rasp watch`: after lost events a new file is checked but not fixed until its next save, since watch cannot tell a save from a file that is no longer ignored. A move in the few milliseconds before a child reads a file cannot be seen.
- Below about 120 MiB of address space the release build does not start.
- From RARE.md, on a very slow disk and still so: `a_burst_of_writes_is_one_or_two_runs` and `the_scripts_of_one_file_share_a_time_limit`. Neither failed here.
- Two or three merge points are worth a look when another batch touches them: `src/engine/walk.rs`, `src/watch/mod.rs`, `crates/rasp-write/src/lib.rs`, `src/tools/rust/unconfirmed.rs`.

## What could not be done here

- Nothing ran on macOS and Windows. The code was compiled and linted for both.
- `cargo test --workspace` cannot compile the test targets of `rasp-oxc-*` and `rasp-oxlint`, as on main; CI leaves them out too. Their library tests that compile were run.
