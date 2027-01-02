# Urgent: your repair goes into 0.1.11 after all. This replaces READ-FIRST-5.md

The release is stopped. Measured on GitHub, 0.1.10 against 0b1a0b578, packages that share aliases through one tsconfig.base.json, a run after ONE change: 20 packages in a circle 0.01 s to 0.39 s, 50 packages with a circle of 5 0.02 s to 1.39 s, 100 packages with a circle of 20 0.03 s to 7.08 s. So normal Nx repositories are hit on every run, not only on the first.

The candidate is 0b1a0b578 plus cbca8ce25, edf53e45a and 4f4cc0edf. Run 53306484063 is measuring it, and 7dc459c1b beside it; the script stands in `git show origin/release-0.1.11-trial:.github/workflows/trial.yml`. Work in this order and push after each point:

1. Correctness first. Memory between tasks is where a wrong "cached" comes from. Tests that run `rasp run` once with several tasks: task A changes a file in a shared folder outside its package, and task B, which reads that folder, must run again. The same for a file that A creates, a file that A deletes, a tsconfig or package.json that A rewrites with the same length and the same time stamp, and a folder reached through a symbolic link. Each test must fail when the clearing of the memory (`far.forget()`) is taken out. Show that in the report.
2. Speed. Targets against 0.1.10 after one change: 100 packages in a flat shape (each uses 2 or 3 others, no chain) at most 0.1 s more; no case of the table above 0.5 s, the long chain of 80 included. If only the chain misses it, write the number first and go on.
3. The check "No command gets slower" did not see a slowdown of a hundred times. Two parts:
   - Into 0.1.11: a counting test, no seconds. A flat workspace of 100 packages with shared aliases, one `run` after one change: count the folders and manifests read from the disk, with a limit that grows with the number of packages and not with its square. It must fail for 0b1a0b578.
   - On a commit of its own, NOT in many-packages-0-1-11: the same shape as a case of scripts/bench.py, `run` after one change and `plan`. It compares with the commit before, and 0.1.11 reads more than 0.1.10 on purpose, so it would be red now. It goes onto main right after the tag, when 0.1.11 is the base. Branch `bench-many-packages`.
4. cbca8ce25 also changes what counts for a key (a star inside of an alias, a path far from the repository). If that part can be left out without touching the speed, leave it for 0.2.0; if not, say so and name the tests that hold it.
5. clippy for all targets, `scripts/clippy-elsewhere.py`, `--no-default-features`, all tests of pipeline, workspaces, watch, daemon and cache.

The finished state goes to a branch `many-packages-0-1-11`: only real commits on top of 0b1a0b578, no notes, no patches folder, no .yml of trials. First line of WORK-REPORT.md on your wip branch: READY FOR 0.1.11 with the commit, or what is missing.
