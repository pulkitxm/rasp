# Findings of rasp watch that rested on a state nobody compared

Branch `watch-unseen-states`, five commits on top of 7db605702 (land-57-next).

## The cause

`Tree::update` compares a file only with the state of its last look. The last steps of seed 484763065 on macOS were:

1. `new/d.js` is removed. The event has not arrived yet.
2. Another write starts a run. Deadcode reads the disk, does not find `new/d.js`, and its finding is called fixed.
3. `new/d.js` is written with the text it had before.
4. macOS merges the events of 1 and 3 into one. The file holds what the tree remembers, so nothing runs again.

The finding stays lost until the next change of a file that deadcode reads. The tree was right about the file and the run was right about the disk that it read; nobody compared the two. macOS shows it because its events are late. Linux does the same when the main loop is in `settle` (up to 1 second in a burst) while a job reads the disk.

The rule: an event for a path says that the path was in a state that watch did not see. When the path now looks as it did before, every run since the last look may have read that other state, so what reads the path has to run once more.

## Reproduced on Linux

`tests/watch/unseen_states.rs`, 11 tests, of which 10 failed on bc201408 and one (a config that was there only for a moment) passed.

- The symptom itself: a linter that waits for the test holds the job back, writes of ignored files keep the main loop in `settle`, the file goes away, deadcode runs, the file comes back. bc201408 printed `0 new, 1 fixed, 0 remaining ... looked for unused code`.
- The other cases stop the watch process with SIGSTOP while its linter reads the changed disk, and let it go on afterwards. The events then arrive merged, as on macOS.

## A second cause, without late events

`Delta::merge` cancelled a file that was created and then removed while a job ran. When that job was the run of the whole project, which does not give way, its answers rested on the file and nothing ran afterwards. In the same way a removed and created file became "changed", so pages that link to it and Python import order were not looked at again. This happens on every system, with every event on time.

## The two fixes, case by case

"land" is `Tree::written_again`, `look_again_at` and `Job::is_awaited` of land-57-next. "own" is what I wrote on bc201408 before I read it. The branch holds the combination.

| What happened during a run | bc201408 | land | own and combination |
| --- | --- | --- | --- |
| A file is removed and written again with the same text (the symptom) | missed | found | found |
| A file held another text for a moment | missed | found | found |
| A watched config held another text for a moment | missed | found | found |
| A config that git ignores was gone for a moment | missed, by the code | missed | found |
| A file is moved away and back, same inode and time of change | missed | missed | found |
| A config above the project held another text | missed | missed | found |
| A file came and went during the run of the whole project | missed | missed | found |
| A file was there only for a moment | missed | missed | found |
| A folder is moved away and back | missed | missed | found |
| A folder was there only for a moment | missed | missed | found |
| Events were lost, and no file differs afterwards | missed | missed | found |
| Pages that link to a file, Python imports and the files ruff selects, after the file was gone and came back | missed | missed, it counts as an edit only | rerun, by the code; only the bookkeeping has a test |

Of the 11 tests bc201408 passes 1, land-57-next 3, the branch 11. The same tests failed each time I repeated them on land-57-next.

Nothing that land finds is missed by the combination. Own had no advantage that the combination lacks.

Both have the same limit on purpose: a path that is written again with the same text is looked at 3 times (own: 2) between two real changes. Without a limit, a build script that writes a source file on every run of clippy would never stop. So a file that is away during four runs in a row, with no real change in between, can still be missed.

What land does better: it is about 40 lines. The combination adds about 180 lines in `src/watch`. It also compares the time of the last status change, so a chmod or a new extended attribute costs one quiet run; land ignores both, and for the same reason misses a file that is moved away and back.

## Measured costs

Linux, 4 cores, 50,000 JavaScript files in 200 folders with one package.json, release build without LTO, all checks, warm. Processor seconds of watch and everything it started. The machine was idle except for the end of the last run of the combination, when I compiled something: its 13.49 may be too high. Two runs of each program, both values shown.

| Step | bc201408 | land | combination |
| --- | --- | --- | --- |
| A real save (3 per run, lowest and highest) | 0.94 to 1.26 | 0.93 to 1.00 | 0.92 to 1.06 |
| The same text saved again, first 3 times | 0 | 0.89 to 1.00 each | 0.93 to 1.07 each |
| The same text saved again, 4th and 5th time | 0 | 0 | 0 to 0.02 |
| chmod of one file | 0 | 0 | 0.96, 0.95 |
| A file there for a moment | 0 | 0 | 0.95, 0.94 |
| A folder of 250 files away for a moment | 0.01 | 0.01 | 0.96, 1.09 |
| An empty folder there for a moment | 0 | 0 | 2.39, 2.78 |
| All 50,000 files written again with the same text | 4.06, 4.17 | 11.97, 12.73 | 12.30, 13.49 |

The dearest single event is an empty folder that comes and goes: 2.4 to 2.8 seconds of processor time, 1.2 to 1.3 seconds of waiting, because nobody knows what was in it and the whole project is looked at again. The limit of three holds for it too.

Resident memory of watch after the start: 134 and 135 MB, 119 and 121 MB, 119 and 119 MB. At the end: 145 and 146 MB, 224 and 230 MB, 231 and 217 MB.

Every look again is one run as after an ordinary save, and it prints nothing when nothing differs. `scripts/bench.py count` against 7db605702, both without LTO: at most 1.3% more instructions (fmt warm), limit 3%.

## Recommendation

Take the combination. It keeps the structure and the limit of land, replaces `Tree::written_again` by one more set in `Delta` (`unseen`), so that jobs, dependents and the Python selection all see it, and learns from the raw events which names came or went.

The commits, each on its own:

1. Look again at configs and moved files that hold what they held before
2. Save the file again from the test itself, not in a race with the end of the run
3. Remember a file that came and went, or went and came back, during a run
4. Look again after a file or folder that was there or away for a moment
5. Run again after lost events, even when no file differs

Commit 2 changes `tests/watch/unix.rs`, which is not one of my files. `a_file_that_a_run_saw_in_between_two_equal_saves_is_checked_again` of land-57-next failed 4 of 6 times on an idle machine with the code of land-57-next (a good run takes 2.4 seconds, I gave each one 25). The new form passed 10 of 10 times with the code of the branch. The tool of the test rewrote the file as it ended; when the event came before the end of the run, watch rightly left the finding out and the test waited for it forever. The test now saves the file itself, after the finding is shown, and asks for the same two summaries.

## Looked at and left as it is

- Python selection (`PythonFiles::learn`): the answer is dropped when the generation moved. It now moves for unseen files too.
- `Gate::judged`: compares the index and each file before and after git answers.
- The lists of ignored configs and of configs above the project: they compared contents only, fixed in commit 1.
- Links, dead links and the fight with other writers: every one looks at the disk again on each event.

## Found outside src/watch, not fixed

`src/tools/lint_cache.rs`, `Inputs::unchanged`: the cache compares its inputs before and after a run. A config that is absent before, there during the run, and absent again after it compares as unchanged, so the wrong answer is stored, and a fresh `rasp lint` repeats it. With the cache on, the test for `.shellcheckrc` ends in that wrong finding even with this fix; my tests turn the cache off for that reason. The time of change of the folder would tell. Three more of my tests failed with the cache on, because the test linter reads files that the real shellcheck is not given; I do not count those as faults.

## What was tested, and what was not

Tested on Linux, on the final code:

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean, for the Rust code only. The C and assembler steps of dependencies ran with stand-ins for the Microsoft tools that write empty files.
- The whole workspace as root. I ran its 708 test programs three at a time instead of with one `cargo test`, which was too slow here. 691 passed. The other 17 passed when I ran them again with the tools that CI installs for them (knip, vulture, ripgrep, ruff, oxlint, prettier). The doc tests passed as well.
- 60 more random seeds of `random_changes_end_in_what_fresh_runs_find_for_many_seeds`: all agree with fresh runs.
- As a user that is not root: `honest_files`, `watch`, `daemon` and 18 other test files that take permissions away or look at unchecked files. All pass except 2 of the 70 tests of `rust_unchecked`. Both stop at files of this machine that only root may read: `rustup_installs_no_toolchain_unless_asked` calls cargo under /root, and `a_finding_in_included_documentation_is_shown_with_its_crate` has to download lychee and could not read the certificates. Both pass as root.

Not tested:

- macOS. No part of this ran there, the seed 484763065 neither. That the macOS failure is this one rests on its log and on the same symptom on Linux.
- Windows, beyond the check above. `tests/watch/unseen_states.rs` is for unix only, because it stops the process with a signal.
- The rows "by the code" in the table.

FIX READY f9594ca8e6d3d3af2e10c72121b013d065d23dd5
