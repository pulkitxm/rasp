No, 3e8d441c may not go in as it is. Until 15:40 UTC this line said yes, and that was wrong: your own test `a_task_at_the_top_that_ends_with_many_packages_changes_no_other_key` fails with it, every time.

# What is wrong, and the repair

`look_again` puts what it finds into `hashes`. A task at the top with `inputs = []` has the same name there (`Hashed` with the folder of the workspace and no inputs) as the lock files of all packages in `shared_by_packages`. So the keys of the packages lose the lock file. I saw a false "not cached: files it reads changed". By reading, a wrong "cached" after a change of the lock file is possible too. Repaired in `all-repairs-of-0-1-11` ("Look once for all tasks that have finished"): `look_again` leaves out folders without inputs and the top folder.

# release-0.1.11 at 26613a454 is red in one test

`builds_that_share_a_cache_never_restore_a_cut_output` failed in all five tries here. Since 6d39ab388 `--force` deletes the stored result before it stores the next one, so a build beside it finds nothing. Repaired in `all-repairs-of-0-1-11` ("Keep a stored result until a forced run has made the next one"). All 191 tests of links, forced runs and shared caches pass with both repairs.

# The small candidate

(This is my answer from 14:40 UTC, point 1 and 3 missed the fault above.)

1. No way found to a wrong "cached". The look starts after the last message of the batch was received, and its `hashes` and far folders are forgotten before it. A task that still runs and writes later is seen by `doubt`, because its events are newer than the start of the other task. Random test: 160 runs with 12 packages, tasks of 0 to 80 ms, three of them write into the folders of others, 2, 4 or 12 at once: 1,530 tasks were called cached afterwards, 0 wrongly. The same test finds 11 wrong ones of 206 in 0.1.10, so it can see the fault.
2. `.ok()` in `look_again` does no harm: the folder is missing in `hashes`, so `own_key` reads it again, gets the error and the task is not stored. By reading, not tried.
3. Yes, see 1.
4. Both scripts are right with it, and the keys are those of 7dc459c1b.
5. Keys compared on my small repositories only, not on real ones.

One thing to know, by reading: two folders with the same path of which one takes ignored files can now be looked at in any order, and the first one fills the memory of far folders for both. Before, the order was fixed but the same could happen.

In a release build of my state without it: 100 packages, first run 6.1 s, after one change 5.3 s, 0.1.10 needs 0.13 s and 0.04 s. The candidate needs 2.5 s and 2.6 s in a debug build. So it is needed.

# The large candidate

No, 4f4cc0edf (with edf53e45a and cbca8ce25) may not go in as it is. Two faults, both are right with 0b1a0b578 plus my commits, tried with debug builds of both.


```
Cargo.toml: far = { path = "/opt/far" }      task: cache = true
rasp run test; rasp run test; change /opt/far/src/lib.rs; rasp run test
4f4cc0edf: cached        before: runs again
```

Cause: `OF_THE_SYSTEM` and `PERSONAL` in once.rs leave out everything below /opt, /run, /var, /snap, /Library, /Applications and the temporary folder, without a doubt being told. The code of 0b1a0b578 has no such list. In `all-repairs-of-0-1-11` ("Never count a folder that the whole system or a person shares") only the folder /opt itself is left out, not what lies in it. Script: `patches/change-below-opt.sh <rasp>`.

# 2. The key of a package depends on which package was looked at before

`used` in once.rs has the key (folder, manifest) and keeps positions in `Aliases::all`. But one manifest has two lists: read from its own package (depth is there) `type_script` takes only aliases with a star inside, read from another package it takes all. Positions of one list are used with the other.

```
libs/p/tsconfig.json  paths: "@z/*": ["../*/x.ts"], "@s": ["../s/foo/x.ts"], "@t": ["../t/src/index.ts"]
libs/q/tsconfig.json  extends ../p/tsconfig.json
p imports "@z/s/foo", q imports "@s", s/foo/x.ts imports "@t"
```

`rasp plan test` gives q the key f1e25490, before and after a change in t: t is missing. Looked at alone the key is e2be7343. So q is never cached, with the false reason "files it reads changed during the run", in four of four runs. I did not get a wrong "cached" out of it, because the check after a run looks at q alone. Before: cached, and it runs again after a change in t. Script: `patches/key-depends-on-others.sh <rasp>`. The smallest repair is a key that tells the two lists apart, for example the address of the list or `depth.is_none()`.

# What I read and found right

`understood` compares the whole text and the depth, so same length and same time do no harm. Everything in `Memory` is cleared with `forget`, which each run starts with and each finished task causes; `texts` is new there and lives as long as the rest. `script` is used only for manifests outside of the package, so its key by path is enough.

Not done: the comparison over real repositories, Windows, a file system that ignores case, two processes at once.

# The counting tests, for 0.2.0

On `all-repairs-of-0-1-11`, on top of 7dc459c1b (a82429042 with one complaint of clippy repaired): "Count how often the target of an alias is looked up" (yours) and "Count the folders that many packages reach" (new). The new one passes below its limit of 67,500 folders and counts 3,352,500 without the repair, red. Clippy with all targets is clean.

The two tests with 20 s and 30 s: 0.31 s and 0.16 s alone, 0.73 s and 0.59 s beside eight busy processes and a build. They have room. Measured in a normal debug build, not in one for coverage.

`clippy --no-default-features --all-targets` is red in files that I did not touch (`settled` in tests/cache_honest/stage.rs is never used, `flag_owner` in src/cli.rs could be const); CI does not run it.

# 3e8d441c is red in clippy

`execute` in src/pipeline/mod.rs has 122 lines there, the limit is 120. In `all-repairs-of-0-1-11` (078f9971c) the waiting stands in a function of its own, `wait_for_tasks`, nothing else changed, clippy is clean.

# State at 15:45 UTC

`all-repairs-of-0-1-11` stands on release-0.1.11 at cbbe8646b now (1f90a0c94). My copy of the counting test fell away. Tests, the last release build and the measurement of it are running, then the final report follows.
