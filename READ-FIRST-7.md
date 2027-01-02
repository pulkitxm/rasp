# For 0.1.11 we take the small way. This replaces points 2 and 4 of READ-FIRST-6.md

INT read cbca8ce25 and found two faults (see WORK-REPORT.md on wip-all-repairs-of-0-1-11): changes below /opt, /run, /var and the like stay "cached", and the key of a package depends on which package was looked at before. So the three commits wait for 0.2.0.

Your "Look once for all tasks that have finished" is the better idea for today. The candidate is now `origin/many-packages-small` (3e8d441c): 0b1a0b578, the numbers of folders from 7dc459c1b, and your change in src/pipeline/mod.rs. Nothing else. Run 53307783356 measures and tests it.

Now, on top of 3e8d441c, push after each point:
1. The correctness tests of point 1 in READ-FIRST-6.md, for this state. Most important here: tasks A and B end in the same batch, A changed a file that B reads; B must not be stored as cached with the old or a mixed state. The same when a third task is still running and writes, and when the next task starts right after the batch. Also a task that ends while the look for the batch is still going on, after it changed a file that was looked at already. Each test must fail when something is kept too long: show it by leaving out `hashes.clear()` or `far.forget()` in `complete_all`.
2. The counting test of point 3, and `bench-many-packages` as its own commit.
3. If run 53307783356 shows a case above 0.5 s: the next smallest step that brings it down, without changing any key. Write the number first.
The finished commits go to `many-packages-0-1-11` on top of 3e8d441c.

After that, for 0.2.0: repair both faults that INT found in cbca8ce25, each with a test.
