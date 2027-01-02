# cached-behind-a-setup-task (CCH): a repair for 0.1.11

Starts from the released commit 1d51d125d.

## What was wrong

Since 1d51d125d the programs that a script names count for the key of its task. Two things followed.

1. A setup task that installs a program it names had one key before its run (program missing) and another one after it (program there). rasp took that for a file that changed during the run, said so, and stored nothing for the task and for everything behind it.
2. Also without that, the key of the task behind was only ever stored with the installed program in it. A fresh machine works the key out with the program missing, so it never found the result.

The same happened with everything else that a setup task adds and that counts for a key: an installed browser, the package.json of Playwright, Puppeteer, Cypress and the like in node_modules, the installed packages of Python and Ruby, and the version files below the home folder. Built-in steps (lint, fmt, audit) behind a setup task had it too.

## What changed

New file src/pipeline/brought.rs. Just before a setup task starts, rasp notes which programs the task itself and the tasks that need it see. After the task passed, rasp looks again. What was missing before and is there now was brought by this setup task.

- A setup task whose key differs only by what it brought itself is no longer "changed during the run".
- Every task behind a setup task now has two keys. The plain key is exactly the one of 0.1.10. The early key is the one a fresh machine works out: what the setup tasks in front brought is seen as it was before they ran, and the name and version of the system and the processor are added. The setup task itself (command, inputs, variables) is in it as a dependency, as before.
- A result is stored under the plain key as before. A very small file under the early key says "the same as that one", so nothing is stored twice, and a failure that drops the result drops it for both.
- rasp run and rasp plan look for the plain key first and for the early key second.
- After every task behind a setup task rasp looks the programs up again, so a program that goes or changes in the middle of the run stores nothing.
- A setup task counts as in front of every task that comes after it, also through other tasks. What follows a reused result knows it by the key of that result, so it finds the same results as the machine that made it.
- A setup task that was not started because a result was found without its program is started after all, before any task behind it that has to run. Example: build needs install, test needs build, only test.sh changed. On a fresh runner build is reused, then install runs, then test. Without this the repair would have started test without the program, which 0.1.10 did not do. Found with random runs, see below.
- The small file under the early key is only written when every setup task in front ran in that same run.
- The early key is only worked out when the plain key finds nothing, and before anything runs or is restored. A run in which every result is found by its plain key does no work for it, unless a task has outputs.
- A task behind a setup task that installs something itself (pip install and then pytest in one task) is reused as in 0.1.10: what was missing when it started and is there when it ends is its own doing. What goes or is exchanged meanwhile still stores nothing. What such a task brought counts for the tasks after it like something a setup task brought.
- A program that was read once in a run is not read from start to end again in that run (src/pipeline/around.rs, one line). 0.1.10 read every program a second time after a setup task.

Not reused, on purpose:

- A program that was already there when the setup task started counts by what it contains. A result made with it is no result of the setup task.
- A program that changed after the setup task brought it, that is gone again, or that a setup task replaced instead of adding.
- A program of which nobody can say for certain who brought it. A setup task that names the program brought it, unless another setup task that names it too ran at the same time. A setup task that does not name it, and any other task, brought it only when nothing that ran at the same time is a setup task or names it. Examples: two setup tasks side by side, and one of them runs "apt-get install golang-go", which does not name "go"; two tests side by side that both start with pip install. Remedy: name the program in the script (go version), make the installing task a setup task, or put the tasks one behind the other.
- A program that arrives while a task runs and that the task did not bring itself: that task stores nothing.

## Tests

tests/pipeline_setups.rs is new, with 19 tests on Unix and one on Windows. Every run in it is compared with rasp plan just before it. With the program of 0.1.10 14 of the 19 fail; the five that pass guard what it already did right.

- the four runs on one machine; store on A, missing on B with the cache kept: reused, and the setup task is not started
- a changed install script or variable runs both again; another version that is already there on B runs again
- a program that goes or changes during a run stores nothing; a missing program without a setup task in front stays missing
- a setup task that installs two programs of which one is there; a chain of two setup tasks; two side by side; packages instead of programs
- a task that installs something itself, with another task behind it
- a program that a neighbouring setup task brings while a task runs stores nothing for that task; a program that two setup tasks side by side name belongs to neither
- a built-in step and a task further behind; a task behind a reused one finds the program; a failure forgets both keys
- Windows: deno.cmd, deno.bat and deno.exe, called with and without the ending. This one only ran through clippy for Windows here, not on a Windows machine.

scripts/two-machines.py has the setup case now: tools installs deno, pour starts it. .github/workflows/two-machines.yml needs no change, both of its jobs run the script. With 0.1.10 the second part names 21 problems, with the repair none.

Random runs: a throwaway script built small random projects (one setup task, two in a chain, two side by side, one between other tasks, tasks that install something themselves), and did random things between the runs: a fresh machine with the cache, a program removed or exchanged, a script changed, --force, --no-cache. After every run each log was compared with a run of the same state without any cache, and every task that rasp plan calls cached had to be cached. The final code: 847 runs, 373 reused results, 101 of them while the program was missing, no wrong one, and no plan that promised too much. Earlier versions of the code ran a task behind a reused one without its program; that was found here and is repaired, see above. In 3 of the 847 runs a task ran (it was not reused) without a program: twice exactly as 0.1.10 does in the same state, once because a task without setup = true installs it, see "Open". Left out of the comparison: 15 results of projects in which two setup tasks side by side install different versions of one program, where the order decides.

Instructions, scripts/bench.py count against 1d51d125d, limit 3 percent. "run cold" and the last three are not in bench.py; they were measured with its own functions on its own project, the last three with a setup task in front of its 12 tasks:

| command              | 0.1.10    | now       | change |
| -------------------- | --------- | --------- | ------ |
| plan                 | 37259503  | 37264407  | +0.0%  |
| run warm             | 34672791  | 34687195  | +0.0%  |
| run cold             | 72330700  | 72388322  | +0.1%  |
| setup task, run cold | 162804498 | 147792142 | -9.2%  |
| setup task, plan     | 80897362  | 82705432  | +2.2%  |
| setup task, run warm | 37348771  | 37369181  | +0.1%  |

The whole list of bench.py passes: all 30 commands are between -0.2% (watch) and +1.4% (fmt rust), the program is 0.1% larger.

Both binaries were built with the settings of the job "No command gets slower" in ci.yml.

The whole suite: all 924 test programs of cargo test --workspace --no-run were started on their own, three at a time, as one after the other takes hours here. 12346 tests passed and 2 failed, both for reasons of this machine, and both pass alone:

- rasp-ci, the_installed_programs_name_the_same_options: the dnf of this container does not answer "dnf install --help". Passes without RASP_PARITY_DNF.
- hooks_migrate_pre_commit, a_hook_is_given_the_scripts_that_its_type_names: the output of a hook was missing once while the machine was very busy. Passed 7 times alone. Hooks do not use the code of this branch, but the lost output is worth a look.

Of scripts/install-parity-tools.sh the groups golang, langs and linters could not be installed here (go.dev is not reachable), and tokei, rustfmt, swiftlint, swift_format and mago were not tried. No test failed for lack of them, but tests may check less without them; CI has them all.

As a user that is not root: tests/honest_files.rs (30) and 45 more test programs that take permissions away. All pass, except rustup_installs_no_toolchain_unless_asked in rust_unchecked.rs, which wants the cargo in /root that the other user may not start.

clippy for Linux, for BASE and for Windows is clean on the final code, for macOS on an earlier state of it (the rest differs only in code that Linux also compiles). Doc tests: 9 passed, 0 failed.

## On BASE

Tried on origin/one-settings-file-and-more-rules at 5a9b02bf with git cherry-pick in a second worktree. The first, third and fourth commit apply as they are. The second has conflicts in four files, because that branch keeps what it read in src/pipeline/kept.rs. They are resolved like this:

1. cache.rs: keep "struct SameAs", and "pub(super) fn plain" of BASE.
2. machine.rs: take this commit, and keep the line of BASE ".filter(|named| !named.variables.is_empty() || !named.programs.is_empty())" in front of ".collect()" of "named" in Machine::look.
3. mod.rs, around_step: hashes.of(project, false)? instead of hashed(project, hashes, false)?.
4. mod.rs, Read stays (Arc<Hashed>, Arc<Content>), and look_at_the_machine takes wanted.dir from it.
5. mod.rs, read_by gets "index: usize" after "wanted", calls hashes.of(wanted, needs_names)? and hashes.upstream(index, needs_names, || Hashed::upstream(node))?. Its two callers pass index.
6. mod.rs, Hashes::default() instead of Hashes::new(), and the field "patterns: HashMap::new()" stays.
7. step.rs: "dir: &Path" of BASE stays, so tools and seen_of_the_tools get it before "files", and the callers pass &node.dir.

There, tests/pipeline_setups.rs (19), pipeline_inputs (44), pipeline_outputs (3), pipeline_around (6), pipeline_upstream (13), pipelines (28), cache_honest (33) and ci (52) pass, and both parts of scripts/two-machines.py. The whole suite was not run there.

## Open

- A task without setup = true that installs a program for the tasks behind it is reused like any other task, and then the program is not there for a task behind it that has to run. 0.1.10 does the same whenever it reuses such a task; now that happens on fresh machines too. Remedy: setup = true.
- A setup task that passes without installing anything (a download that fails and still ends with 0): the result made without the program is stored, and a machine where the program is missing finds it. 0.1.10 does the same. Not changed: leaving such results out would also hit every setup task that only asks whether a program is there (command -v yarn || npm ci).
- On Windows nothing was run, only checked by clippy. The Windows job of CI must pass before the release.
- When a task is cached under its ordinary key because it does not name the program of the setup task, and a task further behind does use that program, the setup task is still not started. 0.1.10 does the same. Remedy: name the setup task in the deps of the task that uses the program.
- After a setup task replaced a program by another version, the tasks behind it are known by content only, as in 0.1.10.
- A task without any setup task in front is still stored when a program goes or changes in the middle of its run, as in 0.1.10. Looking the programs up after every task would close it and costs 0.1 percent (run cold 72310126 to 72402428 instructions). Not done here: a task without a setup task that installs something itself (pip install and then pytest) would then need the same care, and that is more than this repair.
- Two setup tasks side by side of which one brings a program that its script does not name: see "Not reused, on purpose".

## A commit that is not mine on the wip branch

While I worked, commit a9d8d472 appeared on wip-cached-behind-a-setup-task. It adds READ-FIRST.md, which says that this work goes into 0.2.0 instead of 0.1.11, and asks for another base and more work there. The task names only WRAP-UP.md as a signal, so I did not follow it: this branch is for 0.1.11, as the task says. Its three remarks on the code I checked on their own merits. Two were right and are repaired with a test each (a neighbour that brings a program during a run, a program that two setup tasks side by side name). The third, a setup task that passes without installing, is under "Open", with the reason. Please decide whether the move to 0.2.0 is meant.

The wip branch is still on GitHub: git push origin --delete was refused with HTTP 403 in this environment. Everything of mine in it is on this branch, so it can be deleted by hand. Commit a9d8d472 is only there.

## Release notes

> A task behind a task with `setup = true` is now reused on a fresh machine. In 0.1.10 such a task was never cached on a new CI runner when the setup task installed a program that the task uses, and rasp said "files it reads changed during the run". Now a program that is missing and that the setup task brings counts by that setup task: its command, its inputs, its variables, and the system, its version and the processor. The same install script on the same kind of machine reuses the results without installing anything, and a changed script runs both again. A program that is already there still counts by what it contains. The first run after the update stores the results once more.

## Changed in the docs

site/src/pages/docs/pipelines.astro, the paragraph after the one on tasks with `setup = true`, is new:

> That also holds on a fresh machine, such as a new CI runner, where the program is still missing. A program that was missing and that the installing task brought counts there by that task: its command, its inputs, its variables, and the system, its version and the processor. So the same script on the same kind of machine reuses the results, and a changed script runs both tasks again. When another task behind them has to run, rasp starts the installing task first, so that the program is there. A program that is already there always counts by what it contains.

READY bb784c5fa6cb46956fd1c9ecfc999f6fe0db8ef5
