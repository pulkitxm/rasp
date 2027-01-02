# read-the-last-of-0-1-11

Urgent: a release waits for your answer. You have 30 minutes. Push the first answer as soon as you have it, later findings after it.

You are the second, independent reader of the last change to 0.1.11. You did not write any of it. Read `git diff 0b1a0b578 origin/release-0.1.11-trial -- src tests` (leave .github/workflows/trial.yml out). It has three parts:
1. src/pipeline/mod.rs, complete_all, look_again and patience, with Numbers and has_new in src/workspaces/far/mod.rs: after tasks have finished, rasp forgets what it knows about files and looks once for all of them, instead of once for each task.
2. The condition `at == 0 || folder.takes_ignored` in look_again.
3. src/pipeline/cache.rs, link_on_the_way in restore: a stored result is not put back when a link is in the way.

The one question: is there any order of events in which a task is shown as "cached", or is stored under a key, although a file it reads has changed? Think of: two tasks that end together; one that ends, writes or starts while the look is still running; files that are created, deleted, moved or replaced with the same length and time; a folder that cannot be read; links; a folder that git ignores; a task that is skipped, fails or is interrupted; --parallel 1 and many threads; the daemon and watch, which keep rasp running. For 3: can rasp still write, or set permissions, through a link, or leave half a result behind?

Build it and try your suspicions with a real program, not only by reading. A suspicion without a case you have run is named as such.

Push branch wip-read-the-last-of-0-1-11 with WORK-REPORT.md. Its first line is exactly one of:
YES <commit you read>: no way to a wrong cached found
NO <commit you read>: <the shortest case that shows it>
Then the table of what you tried. Do not change the release branches.
