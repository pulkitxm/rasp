# land-65: unread configs, refused resources, and rasp watch (T65)

The file `REPORT.md` of `main` is the evaluation report. This one stands in its place only on this branch. Whoever lands the branch puts the other one back: `git checkout origin/main -- REPORT.md`.

## What is in it

In the order of the merges, each as one merge commit:

1. `wip-land-64` c6be4e5f8, later f707c7a46: land-59 on top of #982 (`train-ci-parts` 4773365a8). `land-64` did not exist on origin.
2. `unread-configs` 8c77a897b (#986)
3. `refused-resources` b54f7ea94 (#987)
4. `watch-wake-ups` 145d85f70 (#988)
5. `watch-late-events` 103d40e1c
6. The fixes of this session, named under "Faults".

Not in it, because they were not finished (only a `wip-` branch): `steady-tests`, `rare-failures`, `cache-honest`.

## One rule and one place for each kind of waiting

| What rasp waits for | Rule | Place |
|---|---|---|
| a free file number | wait up to the shared patience and read again; then name the file and end with 2 | `crates/rasp-write/src/free.rs` |
| a file that was replaced at that moment (ESTALE) | read again at once | `crates/rasp-write/src/unread.rs`, `although_replaced` |
| a read of a file | the check for memory, then the retry after a replacement, then the wait for a free number, in one function | `crates/rasp-write/src/held.rs`, `from_disk` |
| threads | ask before threads start; with too few, work on the thread that is there, or name the cause and end with 2 | `crates/rasp-write/src/spare.rs`, `workers.rs` |
| memory | check the space before a file is read or a pool starts | `crates/rasp-write/src/address_space.rs` |
| a walk | the copy of `ignore` in `rasp-grep` waits at the file, names what it could not read, and goes on when a thread is refused | `crates/rasp-grep/src/ignore` |

Both `unread-configs` and `refused-resources` had their own answer for the same reads and walks. What was joined:

- `from_disk` holds what both sides had put around a read. `crate::engine::read_text` and `read_whole` use the same checks.
- `src/survey.rs::files_below` is the one walk over many threads for `deadcode`, `i18n` and the survey. It asks for threads first (refused-resources), names what it cannot read (unread-configs), and falls back to a walk on one thread.
- The walk of `rasp-oxlint` names refusals by the function that names every other unread file. Its own list of paths and errors is gone.
- `src/watch` read files, folders, git's link and the lists for its children without the wait. It uses the same functions now (fault 3 below).
- The search for notes of unconfirmed fixes (`src/tools/rust/unconfirmed.rs`, from land-59) lists its folder as every other optional folder is listed.

## rasp watch: two answers to the same doubts

`watch-wake-ups` and `watch-late-events` both follow what the loop may have missed, each with sets and counters of its own. There is one mechanism now:

- **One kind of doubt.** Whatever may have been read at the wrong moment (the same text saved again, a name that came and went, a folder that moved away and back, a folder that moved in from elsewhere, lost events) is in `Delta.unseen`, or puts the whole project in doubt.
- **One limit.** `Looks` in `src/watch/mod.rs`: three looks at a path, then a last look one second after the path was left alone. A look that changed the findings starts the count again, at most 20 times. This holds for the look at everything too, which before had a counter of its own.
- **One sleep.** `wakes_at` is the earliest of all times at which something waits, the last look included. `is_finished`, which decides the exit code after Ctrl-C, counts the same things.
- **One rule for "was this file saved?"** in `foreign`: changed and not moved, or new, young and told of as saved; plus what an earlier fix still owes. The simulator of each side checks the rules of both.
- The explorer of `watch-wake-ups` got two more steps: the last look, and messages that wait.

