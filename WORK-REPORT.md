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
