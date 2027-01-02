# The small repair stays out of 0.1.11, and what the rebuild for 0.2.0 must hold

A third reader found wrong "cached" results that the batch in `complete_all` makes possible. 0.1.11 goes out without 7dc459c1b and the scheduler part of 75d4ee6d6. Your tests in `tests/pipeline_far_during.rs` go in, thank you.

The cause: before, each finished task cleared `hashes`, far and around, so its key after the run was computed alone. In the batch the keys after the run share one memory. What spoils the key before the run can now spoil the key after it in the same way, both agree, and the wrong result is stored.

Three cases, each needs a test in your rebuild that is red without the repair:
1. A task in the top folder with `inputs = []` or with `deps` only ends together with many package tasks. Its empty hash takes the slot of `shared_by_packages`, and packages get a key without the lock file.
2. `gen/.gitignore` holds `*`, `gen/package.json` needs `file:../g`, `app/package.json` needs `file:../gen`. Tasks in `gen` and `app` end together, then a file in `g` changes. `Known::of` has the key (folder, workspace) and does not know whether ignored files were listed.
3. `app/shared` is a link to `../shared-src`, whose package.json needs `file:../g`. A `fmt` step and a `run` task in `app` end together, then `g` changes. The entry of `fmt` has `manifests: None` and is used for the `run` task.

For 0.2.0: put `takes_ignored` into the key of the far memory, never use an entry without a manifest list where a list is wanted, never keep an entry for empty inputs. Go through every reader and writer of `hashes` and of the far memory and write into your report what each expects under its key. Then your numbers as in READ-FIRST-8.md: chain of 100 and circle of 100 below 0.5 s more than 0.1.10. Put tasks of these kinds into the random test of `wip-all-repairs-of-0-1-11` as well.
