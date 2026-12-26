# land-65: unread configs, refused resources, and rasp watch (T65)

The file `REPORT.md` of `main` is the evaluation report. This one stands in its place only on this branch. Whoever lands the branch puts the other one back: `git checkout origin/main -- REPORT.md`.

## What is in it

In the order of the merges, each as one merge commit:

1. `land-64` f707c7a46: land-59 on top of #982 (`train-ci-parts` 4773365a8)
2. `unread-configs` 8c77a897b (#986)
3. `refused-resources` b54f7ea94 (#987)
4. `watch-wake-ups` 145d85f70 (#988)
5. `watch-late-events` 103d40e1c
6. `main` 2a970346e, which holds #982 as one squash commit. Its content is exactly `train-ci-parts` 4773365a8 (`git diff` is empty), which was already in here, so that merge changes no file.
7. `cache-honest` 259c9552c. Its base f9594ca8e reached main with #982, so the merge took f9594ca8e as the common base: only the 16 commits of the branch count, and 6 files conflicted.
8. The fixes of this session, named under "Faults".

Not in it, because they were not finished (only a `wip-` branch): `steady-tests`, `rare-failures`.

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
