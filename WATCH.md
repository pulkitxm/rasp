# rasp watch under late, merged and lost file events (WA)

Branch `watch-late-events`, on top of main at 027838e. Result: the property did not hold on the base. It holds now for 20,000 of 20,000 random schedules. 14 faults are fixed, each in a commit of its own, after one commit with the simulator and before one with the random test and three tests of the real program.

## How the lateness is built

`src/watch/late.rs` exists only in unit tests (`cfg(test)`, unix, with the features `js` and `python`). Users get no option.

- `src/watch/writers.rs` gives the unit tests an event source that never tells anything. The simulator sends the events itself, so it can delay, merge, reorder and drop them, or say that events were lost.
- The files, folders, renames and times are real, in a temporary folder. Only the child runs of rasp are replaced: a small `check`, `lint`, `fmt`, `deadcode` and `lint --show-files` that read the disk at that moment and answer from it. Between two reads more saves can happen and more events can arrive.
- `Tree` runs as on macOS: one recursive watch, not one watch for each folder.
- One seed decides the arguments, the first files, the steps and every delay. Threads still take turns as the system wants, so a few schedules need more than one try to show a fault.

Steps: save (in place, replaced, or gone for a moment), save again with the same text, remove a file or folder, rename a file or folder (also into and out of ignored folders, sometimes with only the new name told), change a config or an ignore file, wait until quiet.

What must hold each time it is quiet:

1. The findings of watch are the findings of fresh runs, and nothing is "not finished".
2. The numbers that watch showed last are the numbers of those findings. This check came last, so it is part of only the last two rounds below.
3. No file that was not saved was rewritten.
4. With `--fix`, a file that was saved with new text got its fixes. This is not part of the brief. It keeps rewrites from being "fixed" by never writing. It is not asked for after lost events or after a change of what is ignored, see the limits.
5. Watch becomes quiet: at most 1,000 runs, and it never waits with work left.

Run more schedules:

    RASP_WATCH_FROM=1 RASP_WATCH_SCHEDULES=20000 cargo test --bin rasp -- --ignored many_schedules

## Schedules and seeds

| code | seeds | schedules | failed (a batch is 500 schedules) |
| --- | --- | --- | --- |
| base 7db6057 | 1 to 300 | 300 | 14 |
| first fixes | 1000 to 3999 | 3,000 | 112, then 47 |
| more fixes | 1000 to 10999 | 10,000 | in 7 of 20 batches, then 2, then 0 |
| longer plans, property 4 added | 50000 to 57999 | 8,000 | in 16 of 16 batches, then 6, then 0 |
| later | 300000 to 319999 | 20,000 | 3, and one that hung because of a mistake in the simulator |
| later | 500000 to 519999 | 20,000 | 1 |
| later | 600000 to 619999 | 20,000 | 1 |
| before the last look was added | 700000 to 719999 | 20,000 | 0 |
| before fault 14 was fixed | 800000 to 819999 | 20,000 | 0 |
| the same, property 2 added | 900000 to 911999 | 12,000 | 0 |
| **final code, all properties** | **1000000 to 1019999** | **20,000** | **0** |

Two earlier rounds (seeds 100000 to 119999 and 200000 to 204999) ran on an overloaded machine and hit a limit of 20 seconds that the simulator had then. All 120 schedules that failed only for that reason in the first round passed when they ran again alone. The limit now counts runs. The real faults of those two rounds are in the list below.

## Faults and fixes

Each fix is one commit with small scripted tests, all in `src/watch/late.rs` but one of fault 5, which is in `src/watch/job.rs`. I ran each new test without its fix and saw it fail.

| # | Schedule | Seeds | Fix |
| --- | --- | --- | --- |
| 1 | With `--fix`, an unsaved file younger than two seconds is renamed: it is rewritten. Also when it moves over a known file, when it comes out of an ignored folder, and when its old name gets a new file | 1091, 1020, 1080, 2319, 1388, 2328, 200314 | A file that was there when watch started is known to be unsaved however young it is. A replaced file leaves its identity behind, and a file older than the start is not a save |
| 2 | Only the new name of a rename is told, or it is told first: the file is rewritten and the findings of the old name stay. Also for folders, and for a file that moves while it is fixed | 1014, 3257, 51061, 53514 | The old name is found by the id of the file or folder and is looked at too |
| 3 | A file or folder is moved away and back while a run looks: the run did not see it, the times are the same, the wrong findings stay. Also with only "events were lost" | 1158, 1714, 2533 | The time of the last change of the inode counts too, a told folder means its files, and lost events mean one look at everything |
| 4 | A file vanishes and its event never comes, others do: its findings stay | 3495, 3354 | What a job lists is compared with what is known |
| 5 | A file, a folder or a config is there only while a run looks: findings that come from it stay | 5841, 6752, 9084, 4657, 109787, 305129, 315114, 604331 | A name that came and went is looked at again. A file that was queued as created and then removed no longer cancels out |
| 6 | A file moves while a run fails on it: the failure stays for ever | 9396, 9451 | A failure about a file that was touched during the run is dropped, as findings already were |
| 7 | A file is missing when a run starts and back when it ends: the findings of all other files of that run are lost | 1382 | The run is tried again, at most four times |
| 8 | A Python file is gone while `lint --show-files` runs: it is never linted again | 3751, 4353, 51650 | An unselected file that changed since the question was asked asks again |
| 9 | More than three equal saves, each with something else in between: the last wrong finding stays | 52464 | See "three looks" below |
| 10 | A new file is found by a walk of everything before its own event comes: it is checked and never fixed | 50571, 51540, 51581 | It is remembered, and its event counts as the save |
| 11 | An ignore file changes during a run and changes back: the findings of the wrong set of files stay | 55566, 50728, 54032 | The whole project is looked at again |
| 12 | A file is saved during its late lint fix: the new text counts as written by rasp and `check --fix` never sees it | 302785 | Text that the first fixes did not leave behind gets every fix |
| 13 | A saved file is removed while it is fixed and an unsaved file moves onto its name: the next step rewrites that one | 514745 | Before each step that writes, a file that is another known file is left alone |
| 14 | A run fails on a file whose folder is away. The folder comes back, and the next look finishes the check with the same findings: nothing is printed, and the last line still says "1 check not finished" | none, a test of the real program under load | Watch prints again when the numbers it showed last are no longer true |

## Judgement of look_again_at

**Can it loop with a tool that rewrites its own files?** No, and the test now counts the runs. A tool that writes the same text after each run gets five runs: the first, three looks and one last look. If the findings change every time, the counter starts again at most 20 times. A tool that writes *different* text each time is a real change each time. That was so before, and the pause for echoes slows it down.

**Can three looks be too few?** Yes, in two ways, and both are fixed:

- The counter added up over separate saves (seed 52464). A look that changed the findings now starts it again.
- When each run sees the same text in between, the findings do not change and the counter does not start again. A scripted test found this, not a random schedule. After the third look there is now one last look, a second after the file was left alone.

**Does it cost much after a git checkout that touches many files?** No, a little. All files share one run, and the number of runs is the same as before. 8,000 files, 3,000 of them different between two branches, `--only check,lint`, release builds in turn, 8 rounds each, mean CPU time (the machine was noisy, lowest to highest in brackets):

| | base | now |
| --- | --- | --- |
| checkout B and back at once | 1.38 s (1.04 to 1.77) | 1.51 s (1.13 to 1.94) |
| checkout B | 1.48 s (1.29 to 1.78) | 1.53 s (1.30 to 1.93) |
| checkout A | 1.18 s (0.99 to 1.46) | 1.24 s (1.05 to 1.54) |
| one save (40 each) | 0.059 s | 0.058 s |

My first version made one save twice as slow in this project (a lookup of every file after each job). That is why fix 4 compares two sorted lists instead.

## Limits that stay

- After lost events, or when the event of a file comes before the event of the ignore file that let it in, a new file is checked but not fixed until its next save. Watch cannot tell a save from a file that is no longer ignored, and not writing is the safe side.
- Fix 13 looks before each step. A move in the few milliseconds between that look and the read of the child can still be written to. The simulator does not try this. Closing it needs a child that is told which file it may write.
- Events that are lost several times in a row with no change in between get one look at everything. If each of those runs sees the same wrong state, it stays until the next change.
- Windows tells a folder whenever a file in it changes and has no time of the inode here. So a folder that moves away and back within one run is not noticed there. Nothing got worse compared to the base.
- The simulator runs on unix. I could not run macOS or Windows, only check that the code compiles for Windows. The random test runs with the unit tests on macOS too, for the first time in CI.

## Checks

On the pushed commit unless it says otherwise:

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean. The container has no Windows headers, so one C file of the crate `stacker` was replaced by an empty one and `ml64` by `llvm-ml`. No Rust code is affected.
- `cargo test --workspace --no-fail-fast`, with knip, vulture, prettier, ripgrep, ruff and oxlint in the versions of CI: 8,910 passed, 1 failed, 14 ignored. The one is `the_fast_commands_do_not_load_the_formatters_and_the_linters` in `tests/startup.rs`. It is not caused by this branch: it counts page faults, so it fails when the program is not in the file cache of the system. With a cold cache it failed 6 of 6 times on main 027838e and 6 of 6 on this branch, with a warm one it passed on both. It is not my area, so I left it.
- `cargo test --no-default-features --bin rasp`: 1,092 passed.
- The three tests of `tests/watch/late_events.rs`: 25 of 25 rounds under load. Two of them fail with the program of the base.
- As a user that is not root, with a copy of the project that belongs to that user: `tests/honest_files.rs`, `tests/watch`, the unit tests, `rasp-write` and 23 other test files that take a permission away. All passed. This ran before fault 14 was fixed.
- `scripts/bench.py count --limit 3`: the largest change is +1.3% (lint warm), the binary is 0.1% larger. This was measured before fault 14 was fixed. That fix is one condition that only `rasp watch` reaches.

FIX READY 103d40e1ca30a5a2e066f95f3cc48560450a9d4f
