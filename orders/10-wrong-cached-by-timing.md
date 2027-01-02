# wrong-cached-by-timing

Base: origin/wip-prove-the-second-eyes, or origin/wip-read-the-new-base until that is there. An independent reader found these weak spots in the cache of 0.1.10 and 0.1.11 by reading. Prove or refute each with a real program first; repair what is real, each with a test that is red without the repair.

0. Most important, a condition for 0.2.0. A quicker look for many packages was taken out of 0.1.11 because tasks that end together shared one memory there (branch many-packages-small, complete_all and look_again). Before, each task that ended cleared the memory, so its key after the run was computed alone. If the base or a joined branch has complete_all, look_again or another memory that several tasks share for their keys after the run, prove these three cases:
   - a task in the top folder with inputs = [] or with deps only ends together with many package tasks: its empty hash must not stand in for the files that all packages share (shared_by_packages);
   - gen/.gitignore holds *, gen/package.json needs file:../g, app/package.json needs file:../gen, one task with cwd = "gen" and one with cwd = "app" end together, then a file in g changes: app must run again;
   - app/shared is a link to ../shared-src, whose package.json needs file:../g, a fmt step and a run task in app end together, then g changes: the run task must run again (an entry made without a list of manifests was used for a task that needs the list).
1. Known::of in src/workspaces/far/mod.rs keeps what a folder leads to under (folder, workspace) without takes_ignored. Folder F is wholly ignored by git. Task A reaches it as a guess (empty answer), task B as sure and gets the empty answer: what F leads to is missing in the key of B.
2. Linux: X is hashed, a running task writes new text to X, task D starts and reads it, the old text is written back once. Both keys are the same and doubt with is_one_write in scene.rs accepts the single write, so the result of D is stored under the old key.
3. known_names in machine.rs reads a file again after it was hashed. When a running task changes it in between, the names of the new text are saved on disk under the old hash, and a variable can be missing in later keys.
4. tracked_but_ignored in cache.rs: when git ls-files fails ("dubious ownership" in a container), files that are tracked although ignored are left out of the key without a word. The list is also kept for the life of the process, so the daemon and watch may hold an old one.
5. Outputs are copied after the task has ended. Another running task can change them first, and the changed files are stored as the result.
6. restore leaves files of another state in the output folder and says "cached", such as dist/old.js beside dist/new.js. Decide by what Turborepo and Nx do and say it in the docs; never delete a file that rasp did not write.
7. A folder that a running task swaps for a link after the check in restore and before the write.

Then the random test that compares many runs (wip-all-repairs-of-0-1-11 has one: 12 packages, tasks of 0 to 80 ms, some write into the folders of others): put tasks into it that it never had, because a real fault hid there: tasks in the top folder with inputs = [] or with deps only, setup tasks, tasks with outputs, several tasks in one folder with different inputs, built-in steps beside run tasks, --force, tasks that fail, folders that git ignores, links, changes of the lock file and of other files that all packages share. Let it run for hours. 0 wrong "cached" and no task that runs again without a reason.

Push wip-wrong-cached-by-timing often, WORK-REPORT.md with READY at the end. Finish by 21:00 UTC.
