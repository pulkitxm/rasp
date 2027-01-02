# A task behind a setup task that installs a program is reused on a fresh machine (CCB5)

Start: the released 0.1.10, commit 1d51d125d. Two commits above it, and this report.

## What was wrong

A program that counts for the key of a task (`zig`, `shellcheck`, `ffmpeg` and so on) was missing when the run began, and a setup task in front of the task installed it.

1. After the setup task and the task had passed, the keys were worked out again. The program had gone from missing to there, and rasp took this for "files it reads changed during the run". It stored nothing, neither for the setup task nor for the task.
2. Even with a stored result, a fresh machine worked out the key with the program missing, and that key never matches one with the program's content in it.

So every fresh CI machine installed the program and ran the task again.

## What changed

- A missing program that a setup task in front names now counts by that setup task: its command, its inputs, its variables, and the system, the version of the system and the processor. The text in the key is "`<name>` is installed by a setup task on `<system distribution version processor>`". The command, the inputs and the variables are in the key of the setup task, and that key was already part of the key of every task behind it.
- A program that is there counts by its content, as before.
- There are now two keys for a task behind a setup task that is not up to date. The result is stored under the first one, with the content of the programs, as before. The second one is worked out as things were before the setup task, and under it only a small note is stored (`runs/<key>`), which leads to the first key and lists the content of the programs. A fresh machine finds the note before the setup task starts.
- The note is only written when every program that the setup task names is really on the `PATH` afterwards, and when none of them may have come from a setup task that is not in front of the task. It only counts when the result it leads to is still there and none of the listed programs that are there now has other content.
- After every ordinary task the known programs are compared with the disk, so a program that another task takes away or exchanges during a run is noticed and nothing is stored.
- `rasp plan` uses the same two keys.

New file: `src/pipeline/provided.rs` (with `provided/tests.rs`). `around.rs` and `cache.rs` got 19 and 11 lines, `machine.rs` and `step.rs` none.

## Choices

- **Which programs a setup task names.** The programs rasp knows, when their name is in the command, in a script that the command starts (followed from script to script), in the Makefile or justfile it calls, in the scripts of `package.json` it runs, or in a script or a list such as `Brewfile`, `.tool-versions` or `mise.toml` among its `inputs`. And any other name that the command of the task itself starts, when the setup task has it as a whole word outside of comments. A name too many only costs a run, never a wrong result.
- **A setup task that names a program and does not bring it** (a script that only prints a hint) passes as before, but it never leads to a stored result. So it is started on every new machine. The task behind it is then looked up by the program being missing, as before, and can be cached. In this one case `rasp plan` says "run" for the task and `rasp run` may say "cached" after the setup task ran.
- **A setup task that is up to date** installs nothing more, so nothing changes behind it.
- **Lines of a setup task about Playwright, Puppeteer, Cypress or Patchright** do not promise a browser on the `PATH`, because these keep their own.
- **Two setup tasks name a program and one installs it:** both are in the key.
- **Machine A had the program, machine B installs it:** the keys differ and B runs once.
- **Installation without a version:** the older result is reused, and the docs say so and say how to name the version.

## Proof

**Tests of this repair:** `tests/pipeline_installed.rs`, 24 tests. Each of them runs one or more machines with one cache, and every run also compares `rasp plan` with `rasp run`. 20 of the 24 fail with the released 0.1.10. The other 4 are guards that were right before and have to stay so: a program that is exchanged during a run stores nothing, a setup task that is up to date changes nothing, a program that a task beside it installed is not taken for one of its own setup task, and a setup task that puts nothing on the `PATH` is still not started when its task is cached.

They hold the four runs, the store on A with the program missing on B, the changed script, another version that is already on B, the program that goes away during a run, two programs of which one is there, the chain of two setup tasks, `plan` against `run`, and the five cases of the order: names but does not bring (1), no fixed version and a version in `pass_env` (2), installing task not in `deps` (3), two that name and one that installs (4), A had it and B installs it (5). The Windows forms of program names (`teapot.exe`, `teapot.cmd`, `C:\tea\teapot.cmd`) are 5 unit tests in `src/pipeline/provided/tests.rs`.

**Two machines:** `scripts/two-machines.py` and its workflow have a second project with an installed program. With 0.1.10 it says "PROBLEM an installed program: nothing was stored" and ends with 1, with this change filling and reading both end with 0. The workflow itself was not started.

**Whole suite** on the branch: every one of the 924 test programs of the workspace passes, more than 12,200 tests, and the doc tests. After that only the report changed. They were run in parallel, program by program, and not in one `cargo test --workspace` call, which would have needed more than an hour. Tests that compare with knip, vulture, ruff, oxlint and Prettier first failed because these tools were not on the machine, and passed after `scripts/install-parity-tools.sh`.

**Not root:** the tests of 28 files that take permissions away, or that belong to pipelines and the cache, also pass as an ordinary user: `honest_files` 30, `pipeline_inputs` 43, `pipeline_installed` 24, `pipelines` 28, `cache_honest` 33, `unreadable_configs` 14, `daemon` 32, `watch` 94 and the others.

**Format, clippy, Windows:** `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` are clean. `cargo check --all-targets --target x86_64-pc-windows-msvc` is clean with the stand-in compiler of `scripts/clippy-elsewhere.py`, because this machine has no Windows headers. Clippy for `x86_64-pc-windows-msvc` and `aarch64-apple-darwin` (`-p rasp-cli --all-targets`, warnings as errors) is clean in the same way.

**Instructions**, `scripts/bench.py count` against a release build of 1d51d125d, limit 3 percent:

| command | 0.1.10 | now | change |
| --- | ---: | ---: | ---: |
| plan | 37,310,338 | 37,318,988 | +0.0% |
| run warm | 34,717,493 | 34,731,937 | +0.0% |
| run cold | 72,570,462 | 72,575,835 | +0.0% |

All 30 commands of the benchmark lie between -1.1% and +0.1%, the binary is 0.1% larger. "run cold" is not a command of `bench.py`; it was counted in the same way, in its own example project with an empty cache. That project has no setup task. In the same project with a setup task that names programs, a warm run needs 1.5% more, and the first run with an empty cache 5.1% more (0.9 million instructions, well below a millisecond), because the second key is worked out there. A first version needed 5.5% and 8.7%; now rasp only looks whether a named program is there and does not read it.

**On the BASE** (origin/one-settings-file-and-more-rules, 5a9b02bf): both commits apply with `git cherry-pick` without a conflict. There clippy is clean (run before the last speed change), all 1692 unit tests of the program pass, and so do `pipeline_installed` 24, `pipelines` 28, `pipeline_inputs` 44, `pipeline_outputs` 3, `pipeline_upstream` 13, `pipeline_around` 6, `cache_honest` 33, `docs_examples` 3 and `docs_match` 3. To make this possible the new file is called `provided.rs` and the lines in `mod.rs` and `cache.rs` stand away from those that the BASE changed.

## Open

- WRAP-UP.md on the wip branch says that the version of the other session goes into 0.2.0, because it also covers packages and starts a skipped setup task again when something behind it needs it. This branch is complete for what it covers, and nothing new was started after that note.
- **The same fault exists for things that are not programs on the `PATH`**, in 0.1.10 and still: a setup task that installs Python packages (the list of packages counts for the key of a task that starts `python`), and `npm ci` as a setup task in front of Playwright (the `package.json` of Playwright counts). There rasp still says "is not cached: files it reads changed during the run" and runs again. That is slow and never wrong. It was left out to keep this change small for tonight; the same second key can carry it.
- A setup task that names a program only in an installer that is fetched from the network (`curl https://example.com/install | sh`) is only recognised when the address, the script or the command of the task holds the name of the program.
- A program that is only reached through an installed script is part of the content key, and a stored result is not checked against it before the setup task has run.
- macOS and Windows were not run here. `tests/pipeline_installed.rs` is for Unix only, so on Windows the repair is covered by the unit tests alone.

## For the release notes

> **A task behind a setup task that installs a program is cached again on fresh machines.** When a setup task installed a program that counts for the cache, such as Zig or ShellCheck, 0.1.10 never stored the result ("files it reads changed during the run"), and a fresh CI machine ran both tasks every time. Now a program that is missing counts by the setup task that installs it: its command, its inputs, its variables, and the system, its version and the processor. A program that is already there still counts by its content. An installation that does not name a version reuses the result of the older one, so write the version into the script or into a variable that `pass_env` lists.

## Changed in the docs (pipelines.astro, setup tasks)

> A program that is missing and that a setup task in front names counts by that setup task: by its command, its inputs, its variables, and the system, the version of the system and the processor it runs on. So a new machine of the same kind uses the stored result, and when every task that needs the installing task is cached, rasp does not start it. A program that is there counts by what it contains. A result is stored in this way only when the program is on the `PATH` after the setup task, and a setup task that names a program and does not bring it is started on every new machine.

> An installation that does not name a version, such as `apt-get install -y ffmpeg`, would bring a newer version one day. rasp does not see that: it uses the result of the older version until a task that needs the program has to run again. Write the version into the script, or into a variable that `pass_env` of the setup task lists, and a new version runs both again.

READY cd34888a8e1d94612951fe997f5d08adaa71a841
