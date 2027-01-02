# Windows, Ctrl-Z, cache keys and the page audit

Base: one-settings-file-and-more-rules at 5a9b02bf.

The tests of this branch must run on macOS and Windows before it goes in. Here
there was only Linux; the code for Windows was checked with clippy.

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
- On macOS the programs of the system hide their environment. There rasp
  remembers what runs below it, every 100 ms, and ends a program without a mark
  only when it was seen there.
- When rasp is killed after Ctrl-Z, the helper lets the stopped tasks go on.

Proof: `tests/stopped_runs.rs`, 10 tests that count the beats of every process.
Base: 0 of the first 8 pass. Now: 10 of 10. The ninth (`kill -9` after Ctrl-Z)
was seen to fail before its repair. The tenth (a program that the same script
started is left alone) passes on Linux without the repair too, because the fault
was on macOS only; a unit test holds the decision itself.

Still open: on macOS a program of the system that loses its parent within its
first 100 ms is not remembered, so it goes on after Ctrl-C.

Decision: what a plain task leaves in the background is ended by Ctrl-C and a
request to end too, as the brief asks. After a normal end it stays, as before.

## 2. Windows

Ten commits. Read and repaired with clippy for Windows; the tests that need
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
- To list a folder took an exclusive lock, so a walk listed one folder after the
  other. Lists share it now; only a list and a replacement wait for each other.
  How much time that saves was not measured.

Proof on Linux: the new test for a tool that ends at its limit, the tests of
rasp-write with made-up error codes, and the extended test that looks at every
moment of a replacement. For Windows: seven new tests and two extended ones.

Still open: that the rename of std replaces a file somebody has open is known
from its documentation only, the new Windows test settles it. A target that may
not be written costs up to 310 ms before the error.

## 3. Keys of cached tasks

`tests/pipeline_key.rs` plants a change, runs the task again and expects that it
runs. On the base 16 of the first 17 tests failed, with more than 50 different
changes that gave a wrong "cached"; the one that passed checks that a commit
changes nothing for a task that does not ask for it. Four tests were added
later; three of them failed before their repair with 16 more changes, and the
fourth checks that nothing runs too often. Now all 22 pass.

What the key did not hold, and holds now:

- variables: those that only the command names and rasp left out (`HOME`, `TERM`,
  `COLUMNS`, `GIT_COMMIT`, `RASP_..`), code that takes the whole environment,
  PowerShell, Maven, Java, Swift, batch files, templates and shell scripts of
  more kinds, and 13 more that tools read on their own
- the script that the command starts when no input names it, and scripts that
  such a script starts; `make`, `just`, `npm run` and the like
- the commit, branch, tags and index, when the command, its script or an input
  asks git for them, also in a call over several lines; every branch that such a
  call names, and all of them when rasp cannot tell which one is meant
- files beside the task, when `inputs` leaves them out, and above the folder of a
  task, also above the repository, that choose its tools, the settings of cargo and Gradle at home, programs on a `PATH` that the
  task sets, the shell and the kind of system
- for a step, every config of its tool at home and above the repository

Cost (`scripts/bench.py count`, built as in the job "No command gets slower", the
final tree against the base): `plan` +2.0 %, `run warm` +1.9 %, `watch` +0.6 %,
each of the other 28 commands at most 0.3 %. The program itself grows by 0.5 %.

Decisions: `PATH`, `PWD`, `OLDPWD`, `SHLVL` and `_` never count, the programs on
the path count by their contents. `HOME`, `TERM`, colour and size variables and
`RASP_..` count only when the command itself names them. `CI` counts for a task
that uses Node.js. Git commands in test files do not count.

Still open: a git command whose name is put together at run time, as in
`spawnSync("git", args)`, is not seen; an empty folder is not in a key; the settings of npm at home are
not; a variable whose name is put together at run time cannot be found (the
documentation says to use `pass_env`).

The new parts of a key are not named in the output of the other session that
says why a task ran again (say-why-a-task-ran-again). When both are merged, that
output should name: the variables, git, the called scripts, the files outside.

## 4. `rasp audit web --fix`

What it does now that it did not do before, four commits:

- A PNG over the limit becomes a lossless WebP. A second decoder compares every
  pixel, and the WebP is used only when it is at least 5 % smaller. Image tags,
  `srcset`, preloads and styles point at it; for a built site the sources are
  changed. The PNG is deleted only when git has it and nothing in the project
  names it. The trial undoes it, and a run that was stopped or killed brings
  the pictures back.
- `font-display: auto` and `display=auto` become `swap`, except for icon fonts.
  Fonts without any font-display were repaired before already.
- A link or button that holds only an icon gets an `aria-label` from the title
  of the icon, or from a fixed list of 30 sites for a link to a profile or
  project there. What is not certain is listed with what to do.
- The fixes without a finding of their own can be turned off, as the
  documentation promised.

Before and after, on the public page Agency of Start Bootstrap (MIT) and a page
of our own with two pictures of mkdocs-material (MIT), 8 screenshots in Chromium
with two widths and two pixel densities:

| | warnings | bytes sent | pixels that differ |
|---|---|---|---|
| before | 37 | 2,485,691 | |
| `--fix` | 36 | 2,347,503 | 0 in all 8 |
| `--fix --unsafe` | 15 | 1,830,223 | 0 on Agency, 38 to 964 on the other, each by 1 of 255 |

`--fix` applied 9 fixes; most of them are fonts and names, for which the static
audit has no warning. Servers of others were blocked, so Google Fonts and Font
Awesome did not load. The names were read in the accessibility tree of Chromium.

Decisions:

- No AVIF and no WebP for a JPEG: both lose detail, and the brief allows only
  what looks the same. rasp says so and what to do.
- Chromium rounds half transparent colours of a WebP another way, by one step of
  255. Such pictures need `--unsafe`.
- Three new packages: `png`, `image-webp` and, to write WebP, `webp-rust` 0.5.0.
  The last is young (March 2026) and not widely used. It has no unsafe code of
  its own, and rasp checks each of its files with the other decoder. The writer
  of `image-webp` often made files larger than the PNG. cargo-deny is content.

Proof: 217 tests of `tests/audit_fix.rs` and 251 unit tests of the audit. 17 of
the 20 new tests were seen to fail before; one checks that nothing changes, one
of the others was not tried on the old code.

Still open: a page on another site that links to a deleted PNG breaks; rasp can
see only the project. Lighthouse did not run. Fonts in `.sass` are not read.

## A second reading

On 2 January at 10:26 UTC somebody pushed `READ-FIRST.md` to the wip branch with
what an independent reader had found. The note is commit 517c8cab. Each point about this branch was checked:
4 (SIGSTOP on macOS), 5 (a foreign program on macOS), 6 (branches in scripts),
7 (a file beside the task), 8 (stopped tasks after `kill -9`) and 12 (the lock
on Windows) were right and are repaired, as said above.

The note also asks to move this work onto `wip-settings-with-all-reviews`. The
brief of this session names the base and no note of this kind, so the work stays
on its base. A trial merge with that branch at e3a2dfad has one conflict, the list
of exports in `crates/rasp-write/src/lib.rs`: keep the names of both sides. The
merged tree was not built.

At 11:58 UTC a second note, `READ-FIRST-3.md` in commit 7ae871d1, asked for one more task: end
`rasp daemon serve` when the drive that holds the program itself disappears,
because it then uses a whole core for ever (seen with 0.1.10 on macOS). That is
not done. It is in neither the brief nor the area of this session, and whoever
gives out the work has to decide it. The note names `setrlimit(RLIMIT_CPU)` as a
way; that was not examined here.

## Checks

- All 942 test programs of the workspace, five at a time: 12,619 tests pass, none
  fails, 32 are ignored by their own mark. The comparisons with swift-format,
  SwiftLint, Go, rustfmt of the parity version, pip and dnf skipped themselves,
  because these tools were not installed; nothing here touches them.
- `cargo test --doc`: the workspace has no doc tests.
- As a user that is not root: the 43 test files that take a permission away,
  `pipeline_key`, `stopped_runs` and the 1,711 unit tests of rasp. All pass but
  one test of `rust_unchecked`, which starts the cargo of root by its full path;
  it passes as root.
- `cargo fmt --all --check`, clippy with `-D warnings` for Linux, for
  `x86_64-pc-windows-msvc` and for the oxc crates: clean.
- Each commit from the signals on was checked with `cargo check` by itself.
- Instructions: see part 3, no command above +2.0 %.
- Not run: anything on macOS and Windows.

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
- `rasp audit web --fix` saves a heavy PNG as lossless WebP and may delete the
  PNG, names links and buttons that hold only an icon, and turns
  `font-display: auto` into `swap`. Every fix can be turned off under
  `[audit.web.static.rules]`.
- On Windows a tool that reads a file while rasp replaces it no longer takes the
  file for missing, a file that another program has open can be replaced, and a
  tool that ends right at its limit is not called too slow.

READY d4fb2fbcc7ad8591be8a36f381f85efc568ee7ed
