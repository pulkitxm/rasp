# Commands of rasp when the system refuses threads or memory

Branch `refused-resources`, on top of `main` 027838e (#971), with the two commits of `tails-watch-lsp`.

"Before" is the state where this work starts: the base 7db605702 merged with `tails-watch-lsp` 00fa1a4fe. The latter already made `check` and `spell` name refused threads, so on plain `main` more would fail. "After" is the branch. Between 7db605702 and 027838e only one test file differs.

## What was run

- 49 commands and forms of commands (`rasp --help` lists them; `check --fix`, `grep -l`, `files -x`, `hooks run` and so on count on their own) on a project of 29 files in many languages. The answer without a limit is the reference: exit code, sorted output and every file of the project are compared.
- **Threads refused**, 42 conditions: a pids cgroup of 1 to 12 and 14 to 40 in steps of 3, `ulimit -u` of 2 to 12 and 14 to 40 in steps of 3 above what the user already runs, as a user that is not root, and `RUST_MIN_STACK` so large that no thread with a usual stack starts.
- **Little memory** (`ulimit -v`): 61 limits for the release build (112 to 352 MiB in steps of 4) and 64 for the debug build (312 to 1068 MiB in steps of 12, as the debug image alone maps about 300 MiB).
- `rasp watch` apart, as it does not end by itself.
- 29 forms that change nothing again at every limit from 118 to 175 MiB, 6 times each, with the release build: only 118 fails, before `main`.
- 7 commands (`fmt --check`, `lint`, `doctor`, `check`, `spell`, `deadcode`, `i18n`) on a project of 5,536 files, some of 1 to 2 MiB, with 180 to 460 MiB in steps of 10 and 475 to 1000 in steps of 25, 3 times each: no abort. Before the last fixes `doctor` aborted there at 210 to 250 and 360 to 370 MiB.
- The release build with the full LTO of the profile (26 minutes to link) in the memory and thread sweeps, with the state before the last two commits (floor of `watch`, reserve for each kind of work): clean. The tables show the build without LTO, before and after alike.

How to read a cell: *right* is the same answer and exit code as without a limit; *exit 2* names the cause in a line of its own (one line for each tool or file group that could not run); everything in bold is a defect. *Other code* is explained under "Other exit codes". The two lowest limits of the release build (112 and 116 MiB) are not counted: the system does not start the program there, before and after alike.

## Release build

| Command | Memory, before | Memory, after | Threads, before | Threads, after |
|---|---|---|---|---|
| help | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| check | 38 right, 21 exit 2 | 48 right, 11 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| check-fix | 38 right, 21 exit 2 | 48 right, 11 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| rules | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| explain | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| fmt | 56 exit 2, **3 abort** | 59 exit 2 | 8 right, 26 exit 2, **8 panic** | 7 right, 35 exit 2 |
| fmt-check | 56 exit 2, **3 abort** | 59 exit 2 | 12 right, 17 exit 2, **2 other text**, **11 panic** | 12 right, 30 exit 2 |
| lint | 56 exit 2, **3 abort** | 59 exit 2 | 10 right, 32 exit 2 | 10 right, 32 exit 2 |
| spell | 38 right, 21 exit 2 | 48 right, 11 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| spell-fix | 38 right, 21 exit 2 | 48 right, 11 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| schema | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| schema-validate | 52 right, 4 exit 2, **2 abort**, **1 panic** | 48 right, 11 exit 2 | 34 right, **8 panic** | 34 right, 8 exit 2 |
| env | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| mcp | 28 right, 5 exit 2, 25 other code, **1 abort** | 46 right, 4 exit 2, 9 other code | 32 right, 1 exit 2, 9 other code | 32 right, 10 other code |
| lsp | 51 right, 4 exit 2, **1 abort**, **3 panic** | 56 right, 3 exit 2 | 30 right, **12 panic** | 35 right, 6 exit 2, 1 other code |
| hook | 38 right, 21 exit 2 | 48 right, 11 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| init-agents | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| init-ci | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| init-local-ci | 54 right, 4 exit 2, **1 abort** | 56 right, 3 exit 2 | 39 right, 3 exit 2 | 39 right, 3 exit 2 |
| init | 38 right, 21 exit 2 | 48 right, 11 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| grep | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| grep-files | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 40 right, **2 panic** | 42 right |
| grep-sort | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| files | 54 right, 4 exit 2, **1 abort** | 56 right, 3 exit 2 | 40 right, **2 panic** | 42 right |
| files-exec | 50 right, 4 exit 2, **1 abort**, **4 panic** | 56 right, 3 exit 2 | 28 right, 2 other code, **12 panic** | 32 right, 10 exit 2 |
| files-batch | 54 right, 4 exit 2, **1 abort** | 56 right, 3 exit 2 | 38 right, 2 other code, **2 panic** | 39 right, 3 exit 2 |
| loc | 52 right, 4 exit 2, **3 abort** | 51 right, 8 exit 2 | 42 right | 42 right |
| hooks-run | 53 right, 4 exit 2, **2 panic** | 56 right, 3 exit 2 | 28 right, 6 exit 2, **8 panic** | 30 right, 12 exit 2 |
| hooks-push | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 34 right, 5 exit 2, **3 panic** | 36 right, 6 exit 2 |
| hooks-install | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 39 right, 3 exit 2 | 41 right, 1 exit 2 |
| hooks-list | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 41 right, 1 exit 2 | 41 right, 1 exit 2 |
| config-migrate | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 41 right, 1 exit 2 | 41 right, 1 exit 2 |
| workspaces | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| i18n | 42 right, 4 exit 2, **12 abort**, **1 panic** | 33 right, 26 exit 2 | 34 right, **8 panic** | 34 right, 8 exit 2 |
| audit | 54 right, 4 exit 2, **1 panic** | 48 right, 11 exit 2 | 34 right, **8 panic** | 34 right, 8 exit 2 |
| new | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| run | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 36 right, 1 other code, **5 panic** | 36 right, 6 exit 2 |
| run-words | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 35 right, 2 other code, **5 panic** | 36 right, 6 exit 2 |
| ci | 38 right, 4 exit 2, 11 other code, **4 abort**, **2 panic** | 48 right, 7 exit 2, 4 other code | 19 right, 4 other code, **19 panic** | 22 right, 17 exit 2, 3 other code |
| plan | 54 right, 4 exit 2, **1 panic** | 56 right, 3 exit 2 | 34 right, **8 panic** | 42 right |
| plan-check | 54 right, 4 exit 2, **1 panic** | 56 right, 3 exit 2 | 34 right, **8 panic** | 42 right |
| audit-merge | 59 right | 59 right | 42 right | 42 right |
| tasks | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| deadcode | 46 right, 4 exit 2, **6 abort**, **3 panic** | 48 right, 11 exit 2 | 34 right, **8 panic** | 34 right, 8 exit 2 |
| doctor | 35 exit 2, 16 other code, **2 abort**, **6 panic** | 59 exit 2 | 12 right, 10 exit 2, 4 other code, **16 panic** | 12 right, 30 exit 2 |
| daemon-status | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| cache-stats | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| cache-clean | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| licenses | 55 right, 4 exit 2 | 56 right, 3 exit 2 | 42 right | 42 right |
| watch | 4 exit 2, 41 other code, **1 other text**, **2 abort**, **11 panic** | 17 exit 2, 42 other code | 6 exit 2, 12 other code, **24 panic** | 14 exit 2, 28 other code |
| **all** | 2288 right, 482 exit 2, 52 other code, **44 abort**, **25 panic** | 2405 right, 473 exit 2, 13 other code | 1726 right, 153 exit 2, 24 other code, **2 other text**, **153 panic** | 1765 right, 279 exit 2, 14 other code |

The last row counts every command but `watch`.

## Debug build

| Command | Memory, before | Memory, after | Threads, before | Threads, after |
|---|---|---|---|---|
| help | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 42 right | 42 right |
| check | 55 right, 8 exit 2, **1 abort** | 59 right, 5 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| check-fix | 55 right, 8 exit 2, **1 abort** | 59 right, 5 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| rules | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 42 right | 42 right |
| explain | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 42 right | 42 right |
| fmt | 61 exit 2, **2 abort**, **1 panic** | 37 right, 27 exit 2 | 8 right, 25 exit 2, **9 panic** | 8 right, 34 exit 2 |
| fmt-check | 1 right, 60 exit 2, **2 abort**, **1 panic** | 36 right, 28 exit 2 | 12 right, 17 exit 2, **2 other text**, **11 panic** | 12 right, 30 exit 2 |
| lint | 60 exit 2, **4 abort** | 34 right, 30 exit 2 | 10 right, 32 exit 2 | 10 right, 32 exit 2 |
| spell | 55 right, 8 exit 2, **1 abort** | 59 right, 5 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| spell-fix | 55 right, 8 exit 2, **1 abort** | 59 right, 5 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| schema | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 42 right | 42 right |
| schema-validate | 61 right, 2 exit 2, **1 abort** | 60 right, 4 exit 2 | 34 right, **8 panic** | 34 right, 8 exit 2 |
| env | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 42 right | 42 right |
| mcp | 54 right, 3 exit 2, 6 other code, **1 abort** | 58 right, 3 exit 2, 3 other code | 32 right, 1 exit 2, 9 other code | 32 right, 10 other code |
| lsp | 60 right, 2 exit 2, **2 panic** | 62 right, 2 exit 2 | 27 right, **15 panic** | 36 right, 6 exit 2 |
| hook | 55 right, 8 exit 2, **1 abort** | 59 right, 5 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| init-agents | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 42 right | 42 right |
| init-ci | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 42 right | 42 right |
| init-local-ci | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 39 right, 3 exit 2 | 39 right, 3 exit 2 |
| init | 55 right, 8 exit 2, **1 abort** | 59 right, 5 exit 2 | 34 right, 8 exit 2 | 34 right, 8 exit 2 |
| grep | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 42 right | 42 right |
| grep-files | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 40 right, **2 panic** | 42 right |
| grep-sort | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 42 right | 42 right |
| files | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 40 right, **2 panic** | 42 right |
| files-exec | 61 right, 2 exit 2, **1 panic** | 62 right, 2 exit 2 | 26 right, 6 other code, **10 panic** | 29 right, 13 exit 2 |
| files-batch | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 38 right, 2 other code, **2 panic** | 38 right, 4 exit 2 |
| loc | 61 right, 2 exit 2, **1 abort** | 61 right, 3 exit 2 | 42 right | 42 right |
| hooks-run | 59 right, 2 exit 2, **1 abort**, **2 panic** | 62 right, 2 exit 2 | 28 right, 6 exit 2, **8 panic** | 31 right, 11 exit 2 |
| hooks-push | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 32 right, 6 exit 2, **4 panic** | 35 right, 6 exit 2, 1 other code |
| hooks-install | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 40 right, 2 exit 2 | 41 right, 1 exit 2 |
| hooks-list | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 41 right, 1 exit 2 | 41 right, 1 exit 2 |
| config-migrate | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 41 right, 1 exit 2 | 41 right, 1 exit 2 |
| workspaces | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 42 right | 42 right |
| i18n | 56 right, 2 exit 2, **6 abort** | 54 right, 10 exit 2 | 34 right, **6 panic**, **2 hang** | 34 right, 8 exit 2 |
| audit | 61 right, 2 exit 2, **1 abort** | 60 right, 4 exit 2 | 34 right, **8 panic** | 34 right, 8 exit 2 |
| new | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 42 right | 42 right |
| run | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 35 right, 2 other code, **2 panic**, **3 hang** | 36 right, 6 exit 2 |
| run-words | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 35 right, 2 other code, **2 panic**, **3 hang** | 36 right, 6 exit 2 |
| ci | 54 right, 2 exit 2, 5 other code, **1 abort**, **1 panic**, **1 hang** | 59 right, 3 exit 2, 2 other code | 20 right, 3 other code, **16 panic**, **3 hang** | 22 right, 18 exit 2, 2 other code |
| plan | 60 right, 2 exit 2, **2 abort** | 62 right, 2 exit 2 | 34 right, **8 panic** | 42 right |
| plan-check | 60 right, 2 exit 2, **2 abort** | 62 right, 2 exit 2 | 34 right, **8 panic** | 42 right |
| audit-merge | 63 right, **1 abort** | 64 right | 42 right | 42 right |
| tasks | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 42 right | 42 right |
| deadcode | 60 right, 2 exit 2, **1 abort**, **1 panic** | 60 right, 4 exit 2 | 34 right, **6 panic**, **2 hang** | 34 right, 8 exit 2 |
| doctor | 37 exit 2, 20 other code, **3 abort**, **4 panic** | 36 right, 28 exit 2 | 12 right, 10 exit 2, 4 other code, **16 panic** | 12 right, 30 exit 2 |
| daemon-status | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 42 right | 42 right |
| cache-stats | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 42 right | 42 right |
| cache-clean | 61 right, 2 exit 2, **1 abort** | 62 right, 2 exit 2 | 42 right | 42 right |
| licenses | 62 right, 2 exit 2 | 62 right, 2 exit 2 | 42 right | 42 right |
| watch | 2 exit 2, 50 other code, **2 abort**, **10 panic** | 34 right, 6 exit 2, 24 other code | 6 exit 2, 9 other code, **1 other text**, **26 panic** | 14 exit 2, 28 other code |
| **all** | 2701 right, 343 exit 2, 31 other code, **47 abort**, **13 panic**, **1 hang** | 2895 right, 236 exit 2, 5 other code | 1720 right, 152 exit 2, 28 other code, **2 other text**, **143 panic**, **13 hang** | 1763 right, 282 exit 2, 13 other code |

## What was wrong, and what changed

| Cause | Change |
|---|---|
| `std::thread::spawn`, `scope.spawn` and the global pool of rayon panic when the system refuses a thread | Every entry point asks with `start_workers` or `can_start` first. Where one thread is enough (`plan`, `loc`, `files`, `grep`, tasks, `run`), the work is done on the thread that is there. Otherwise exit code 2 with "cannot start the threads that ..." |
| `can_start` answered while its own threads were still ending, so the threads that followed were refused | It waits until they are gone (`crates/rasp-write/tests/can_start.rs`) |
| mimalloc reserves 1 GiB or 128 MiB at once and glibc 64 to 128 MiB for each thread that first allocates. How much space is left was therefore a matter of chance, and a check before an allocation proved nothing | Only when `ulimit -v` is below 16 GiB, and only on Linux with glibc, rasp starts itself once more with `MALLOC_ARENA_MAX=1` and `MIMALLOC_ARENA_RESERVE=0`. The space that is left is then exact. The programs, tasks and hooks of the user do not see these variables. Without a limit this costs one `getrlimit` |
| More threads and stacks than fit | rasp starts as many as fit. A number in `RAYON_NUM_THREADS` is a demand and is refused instead when it does not fit |
| A large file is read and parsed although the memory for it is missing | The space is checked before each file, with what the other threads are about to use. A file that does not fit is named, the others are still checked, and the exit code is 2 |
| Some commands need a fixed amount before their first check | `lint`, `fmt` 42 MiB, `i18n` 96, `doctor`, `loc` 32, `ci` 24, each named in the message |
| Unread files were left out of `lint` and `doctor` one line for each, or counted as checked when an engine did not start | One line for all files that the limit left out; an engine that did not run makes the answer incomplete with exit code 2 |
| The SQL helper filled the address space with threads and then aborted, or ended without a reason | It keeps 40 MiB for each worker, and its exit code tells whether a thread or memory was missing |

The price: rasp now refuses at some limits where it used to work by luck. `i18n` asks for 96 MiB, so it gives the right answer at 33 instead of 42 of the 61 limits, but never aborts (13 times before). `loc` loses one limit, `doctor` and `fmt` none.

## Other exit codes

- `rasp mcp` and `rasp lsp` answer the editor or agent with an error of the protocol that names the cause, and exit 0 when they are told to stop.
- `rasp ci` exits 1 when a task fails. When the task is `rasp check` and that was refused, the log of the task names the cause.
- A hook or task whose own shell is refused ("Cannot fork") ends with the exit code of that shell.
- `init --local-ci` with room for a single process writes `rasp.toml` whole, then says that it cannot run git, exit 2.

## What cannot be avoided

- Below about 120 MiB the release build is not started at all: the image maps about 118 MiB. The kernel ends it at 80 to 100 MiB, the loader refuses it at 112 (exit code 127), and the standard library aborts before `main` at 116 to 118. The same holds for the debug build at about 312 MiB and below. No code of rasp runs then.
- An abort of the allocator cannot be caught. The checks are estimates (for each byte of a file 16 bytes of memory to read, 64 to lint, 96 for `doctor`, 128 to format), so a file that needs far more than that can still abort.
- glibc aborts when a started thread cannot map its thread-local storage or signal stack. The room that `threads_that_fit` keeps makes this unlikely, not impossible, when another thread takes that room at the same moment.
- Some formatters start a thread with a 64 MiB stack for one file in a helper crate, without a check of their own. The pool keeps that much free for each of its threads.
- With `ulimit -v` of 16 GiB or more the allocators keep their reserves.
- `rasp files` with colours restores the terminal on Ctrl-C through a thread; when that is refused, Ctrl-C ends rasp at once.
- macOS and Windows have no `ulimit -v` that works like this one; there only the refused threads matter, and they could not be run here.

## Decisions

- One run gives one line for each tool that did not run, not one line for the whole run: `lint` and `doctor` start several engines, and each can fail for a reason of its own.
- `watch` keeps running when a check is refused later. It prints the cause and "checks not finished", since the next save may find more threads.
- `RAYON_NUM_THREADS` keeps its meaning in the formatter: the number is used or refused, never lowered in silence.

## Checks

All on b54f7ea94, after the rebase onto 027838e, in a Linux container:

| Check | Result |
|---|---|
| `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo test --workspace --no-fail-fast` with the tools of the parity tests in CI's versions (rustfmt, ripgrep, ruff, knip, vulture, prettier, oxlint, shfmt, shellcheck, hadolint, typos, actionlint, sqruff; not Swift, Kotlin, Dart, clang, PMD, mago, RuboCop, lychee) | 8,903 passed, 0 failed, 13 ignored |
| 34 test files that take permissions away, among them `honest_files`, or that belong to the area, as a user that is not root | pass |
| `scripts/bench.py count --limit 3`, both builds as in CI, against `main` 027838e | passes, largest change +0.4% (`loc`), binary +0.1% |
| `cargo check --all-targets --target x86_64-pc-windows-msvc` | no error, no warning; with a stand-in for the C compiler, so only Rust code was checked |
| `cargo check --bin rasp --target aarch64-apple-darwin`, same stand-in | no error, no warning |
| The 6 new tests of `tests/refused_threads.rs` against the "before" binary | 5 fail, as they should; the sixth (`a_limit_on_memory_changes_no_setting_of_a_task`) guards against a side effect of the new code |

Not run: the tests on macOS and Windows.

FIX READY b54f7ea94d4dc1f49adc0e45df2efe5291a86df3
