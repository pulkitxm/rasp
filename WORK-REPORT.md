# Windows, Ctrl-Z, cache keys and the page audit

Not finished: the WebP part of the page audit is still in work, and the whole
set of tests is running (788 of 942 programs so far, one unit test failed and is
repaired). Base: one-settings-file-and-more-rules at
5a9b02bf.

## 1. Ctrl-Z, Ctrl-C and a closed terminal

What was wrong, shown with real pseudo terminals on the untouched build:

- Ctrl-Z stopped rasp and the plain tasks. A task of its own session (`source`,
  `serves`, a deploy), a tool in a group of its own and all they had started
  went on. The same happened when the whole group got SIGSTOP.
- Ctrl-C, SIGTERM and a closed terminal left children behind: those in a group
  of their own and those whose parent had already ended.
- The time in which rasp stood still counted for the time limits, so a tool was
  called too slow after `fg`.

What changed (`src/child/still.rs`, `src/child.rs`, `src/child/listen.rs`):

- SIGTSTP stops all that rasp started, then rasp; SIGCONT lets all go on.
- A small helper process does the same when rasp is stopped by SIGSTOP, which no
  program can hear. It starts only when something runs outside the group of
  rasp: at once for a task of its own session, after 500 ms for a tool.
- Every end stops the tasks with all they started. A process that lost its
  parent is found by the mark `RASP_STARTED_BY` in its environment. Without the
  mark rasp touches nothing, so a program that only shares the group is safe.
- The daemon of rasp is never stopped or ended by this.

Proof: `tests/stopped_runs.rs`, 8 tests that count the beats of every process.
Base: 0 of 8 pass. Now: 8 of 8.

Decision: what a plain task leaves in the background is ended by Ctrl-C and a
request to end too, as the brief asks. After a normal end it stays, as before.

## 2. Windows

Nine commits. Read and repaired with clippy for Windows; the tests that need
Windows have not run, CI must run them.

- A file that rasp is replacing was "missing" for a moment to about 130 raw
  checks in 41 files of `src/tools`, to the walk and to two cache keys. They all
  ask `rasp_write` now.
- A tool that ended while rasp measured it was called too slow or too large.
  rasp asks once more before it stops a tool.
- After a kill only the first process was waited for. rasp now waits until the
  job holds no process, for 3 seconds at most, and tries for a second to remove
  a file that is still held.
- A rename over a file that somebody has open was refused. rasp now uses the
  rename of std and waits up to 310 ms for a program that lets nobody remove the
  file; a sharing violation counts as a lost race in the cache too.

Proof on Linux: the new test for a tool that ends at its limit, the tests of
rasp-write with made-up error codes, and the extended test that looks at every
moment of a replacement. For Windows: seven new tests and two extended ones.

## 3. Keys of cached tasks

`tests/pipeline_key.rs` plants a change, runs the task again and expects that it
runs. On the base 16 of the first 17 tests failed, with more than 50 different
changes that gave a wrong "cached"; the one that passed checks that a commit
changes nothing for a task that does not ask for it. Now all 18 pass.

What the key did not hold, and holds now:

- variables: those that only the command names and rasp left out (`HOME`, `TERM`,
  `COLUMNS`, `GIT_COMMIT`, `RASP_..`), code that takes the whole environment,
  PowerShell, Maven, Java, Swift, batch files, templates and shell scripts of
  more kinds, and 13 more that tools read on their own
- the script that the command starts when no input names it, and scripts that
  such a script starts; `make`, `just`, `npm run` and the like
- the commit, branch, tags and index, when the command, its script or an input
  asks git for them
- files above the folder of a task, also above the repository, that choose its
  tools, the settings of cargo and Gradle at home, programs on a `PATH` that the
  task sets, the shell and the kind of system
- for a step, every config of its tool at home and above the repository

Cost (`scripts/bench.py count`, built as in the job "No command gets slower"):
`plan` +1.9 %, `run warm` +1.9 %, every other command between -1.2 and +0.2 %.
The first version cost `plan` 4.5 %; it copied the names of all files for every
task and read every file twice.

Decisions: `PATH`, `PWD`, `OLDPWD`, `SHLVL` and `_` never count, the programs on
the path count by their contents. `HOME`, `TERM`, colour and size variables and
`RASP_..` count only when the command itself names them. `CI` counts for a task
that uses Node.js. Git commands in test files do not count.

Still open: an empty folder is not in a key; the settings of npm at home are
not; a variable whose name is put together at run time cannot be found (the
documentation says to use `pass_env`).

The new parts of a key are not named in the output of the other session that
says why a task ran again (say-why-a-task-ran-again). When both are merged, that
output should name: the variables, git, the called scripts, the files outside.

## What the release notes must say

- Ctrl-Z stops all that a run started, and `fg` lets all go on together. Ctrl-C,
  a request to end and a closed terminal end every task with what it started,
  also what a task left in the background.
- A task is no longer "cached" after a change of: a variable that its command or
  files read in one of the ways above, the script it starts, the commit, branch
  or tag it asks git for, `rust-toolchain.toml`, `.nvmrc`, `.tool-versions` and
  the like above its folder, and configs of its tools at home or above the
  repository. Every task runs once more after the update, because every key
  changes.
- On Windows a tool that reads a file while rasp replaces it no longer takes the
  file for missing, a file that another program has open can be replaced, and a
  tool that ends right at its limit is not called too slow.
