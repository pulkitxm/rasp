# WORK-REPORT: rasp on every system (SYS)

Every row of the table was tried or is marked as impossible here with its reason. Every fault that a command showed is repaired in a commit of its own, with a test that fails without the fix, except the ones under "Left as it is".

## How it was tried

One small project with a file of each language that rasp reads. On each system a script ran, on fresh copies of it: `--version`, `init`, `check`, `lint`, `fmt --check`, `spell`, `grep`, `files`, `loc`, `deadcode`, `ci import`, `ci`, `fmt` (and compared all files after it), `check --fix`, `hooks install`, a commit through the hook, `hooks run`, `lsp` with one opened file and one format request, `watch` with one saved file, and `check` through the daemon, `daemon status` and `daemon stop`. Texts and exit codes were compared with those on Debian 13 (the text, the errors and the exit code of each command). "Same" means: no difference but times, process numbers and the order of `grep`.

The binaries were built from this branch: static musl for x86_64 and aarch64, and a glibc build where a library had to be preloaded (clock, 64 cores). Gentoo, Void, Nix, busybox, distroless, Amazon Linux 2023, the file systems and the small terminals were tried with the binary of main, where no fault of rasp showed or where the fix is in this branch; Debian, Wolfi, the odd folders and the missing TMPDIR once more with the last build; the rest with builds in between.

## The table

| System or way to install | Result |
| --- | --- |
| Homebrew on Linux, formula of the release, brew 4.6.20 (the `latest` image) and 7.0.22 | Installs, runs, uninstalls. Fault 1: 4.6.20 read the version as `64-unknown-linux-musl`, so `brew test` failed and no upgrade was offered. Repaired. |
| arm64 Linux, glibc (Debian 13 under qemu-user) | Same. The daemon starts at the second command, because under emulation it is slower than a command waits; answers are the same. |
| arm64 Linux, musl (Alpine under qemu-user) | Same, but clang-tidy has no build for musl on arm64 and google-java-format needs a JDK: one sentence each, exit code 2. |
| Amazon Linux 2, Oracle Linux 8 | Fault 2: google-java-format needs glibc 2.34 and stopped with a loader error. Repaired: it uses the jar as on musl, and says that it needs a JDK. All else same. The rpm of the release installs, runs and is removed. |
| Amazon Linux 2023 | Same. The rpm installs, runs and is removed. |
| Gentoo | Same (clang-tidy finds the C++ headers that are installed there). |
| Void with musl | Same, Java formatting needs a JDK and says so. |
| Nix (image nixos/nix) | Static binary runs. clang-tidy and google-java-format cannot start there and say what is missing, exit code 2. The flake evaluates here (`nix eval .#packages.x86_64-linux.rasp.drvPath`); its build is what nix.yml runs in CI, it was not repeated here. NixOS itself needs systemd and a virtual machine, which this container has not. |
| Wolfi | Fault 3: clang-tidy lacks libstdc++.so.6 and every file showed the raw loader error. Repaired: one sentence, exit code 2. The apk installs, runs and is removed. |
| distroless (static), no shell, no git | check, fmt, lint, ci, grep work. Fault 4: a task of rasp.toml that needs `sh` said only "No such file or directory". Repaired. Hooks need git and say so, exit code 2. install.sh is impossible there: no shell. |
| busybox without bash, git and certificates | Same as on musl. Downloads work without certificates of the system (seen with files.pythonhosted.org; github.com goes through a proxy with its own certificate here, so it was refused, which is right). |
| install.sh (with the changes of the branch release-ready) on Amazon Linux 2 and 2023, Oracle Linux 8, Gentoo, Void, Nix, Wolfi, busybox | Installs, or names the missing tar or xz. Faults 5 and 6 below. The release was served from a folder by a stand-in for curl, because the repository is private. |
| User without a name and without a home folder (`--user 12345`, HOME not set) | Same. |
| Root folder that is read-only, no place for temporary files | check, spell, files, loc, grep and most of lint and fmt work; what needs a temporary file (shellcheck for scripts in other files, lychee, Java, watch) says "Read-only file system" with the path, exit code 2. Tools that would be downloaded name RASP_TOOLS_DIR. |
| tmpfs, overlayfs | Same. The daemon does not run on tmpfs, by design (server.rs, `dependable`). |
| File system that ignores case (NTFS through lowntfs-3g with ignore_case) | Same but for names that the driver lists in lower case. |
| File system without hard links (FAT through fusefat) | rasp works. All files count as executable there, so EXE002 is reported, as by Ruff. git itself cannot `init` there. |
| exFAT (exfat-fuse 1.4.0) | The driver itself crashes at renameat2 with RENAME_EXCHANGE; the file stayed whole. A fault of the driver. The kernel here has no exfat, vfat or casefold. |
| Home and project with spaces, quotes, `$`, backticks, `&`, `;`, brackets, umlauts | Fault 7 (`$`). Same after the fix. |
| Home and project with a line break | Fault 8 (clang-tidy) and 6 (install.sh). Same after the fix. |
| Home and project with bytes that are not UTF-8 | Faults 9 to 14. Same after the fixes, but for two things: the diff of `fmt --check` for Python, which the code of Ruff prints, shows the whole path, and the daemon does not run, so commands do the work themselves. |
| LANG not set, LANG and LC_ALL tr_TR.UTF-8 | Same (LANG is not set in most of the images above). |
| TMPDIR that is missing or closed | Fault 15: watch did not start; Java, lychee and shellcheck in scripts failed. Repaired. install.sh: fault 5. |
| TMPDIR that is full | What needs it fails with "No space left on device", exit code 2; all else is the same and no file is harmed. |
| Home that is full | Same. |
| Terminal with 1 column, 0x0, 1x1; no terminal | No command crashes. No terminal: every run above. |
| TERM=dumb | Fault 16: colours, a spinner and codes that clear the screen. Repaired. |
| Clock in 1970 and in 2040 | Same with installed tools (libfaketime, wall clock only; with the monotonic clock changed as well, its wait calls never end, which is not rasp). In 1970 a download is refused with "certificate not valid yet", exit code 2. |
| 1 core, 64 cores | Same (cpuset; a preloaded library that reports 64 cores). |
| 256 MB of memory, no swap | Same. |
| Windows | Release 0.1.6 under Wine 10: odd names, paths of more than 360 characters and paths in the wrong case give the right answers. New tests for these run in CI. |
| macOS | Impossible to run here. Code read, new tests run there in CI. |

## Faults and fixes

1. `packaging/homebrew/rasp.rb` names its version. `scripts/check-recipes.sh` stops without it. `version_scheme 1` lets those who have the misread version upgrade. brew 7 `audit --strict` calls the version redundant; the tap is our own, so it stays.
2. `Format Java without the native formatter where glibc is older than 2.34`
3. `Name the library that a tool needs and the system lacks`
4. `Name the shell that a task needs and the system lacks`
5. `Install without the folder that TMPDIR names`: only an error of mktemp before.
6. `Install below a home folder with a line break in its name`: install.sh wrote its PATH line into two wrong files.
7. `Check Python below a folder with a dollar sign in its name`: Ruff read the cache folder as a variable, so no Python was linted or formatted.
8. `Read clang-tidy below a folder with a line break in its name`: findings had half a path.
9. `Show short paths below a folder whose name is not UTF-8`: Ruff, clang-tidy and links showed a broken absolute path.
10. `Format Java below a folder whose name is not UTF-8`
11. `Lint PHP below a folder whose name is not UTF-8`
12. `Let the hooks find rasp in a folder whose name is not UTF-8`: the hook was skipped and the commit went through unchecked.
13. `Take flags with a path that is not UTF-8`: `--stdin-filepath` and `--ignore-path` said that they need a value.
14. `Check files in the editor below a folder whose name is not UTF-8`: the language server checked nothing there.
15. `Work on when TMPDIR is missing or closed`: falls back to /tmp, /var/tmp and the cache folder of rasp.
16. `Print no codes on a terminal that calls itself dumb`; FORCE_COLOR still works.

`Test odd names, long paths and letter case on every system` adds tests that run on macOS and Windows in CI and passes without a fix.

## Left as it is

- install.sh with HOME not set ends at once with the shell's "HOME: parameter not set". Nothing is changed.
- TMPDIR that is full is not left for another folder: rasp says that no space is left.
- `rasp check SRC` where the folder is `Src` shows `SRC/...` on a system that ignores case, as git does.
- install.sh changes the lines beside those that release-ready changes (the line of mktemp and the test script). Keep both changes when the branches meet.

## Numbers before and after

- Differences to Debian, in files of answers, without those of time and process numbers: folder with bytes that are not UTF-8 from 12 to 3 (path in Ruff's diff twice, no daemon); missing TMPDIR, `$` and line break: to 0; Wolfi: raw loader errors to one sentence.
- Instructions (`scripts/bench.py count --limit 3`, both binaries built as in the job "No command gets slower"): from -0.2% to +0.1% for the 20 commands, start +0.1%, size of the binary -0.0%.

## Checks

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`: clean.
- `scripts/clippy-elsewhere.py` (clippy for x86_64-pc-windows-msvc and aarch64-apple-darwin, all targets, with a stand-in for the C compiler; it includes what `cargo check` finds): clean.
- All tests of the workspace, 713 programs, built by `cargo test --workspace --no-run` and run three at a time from the folder of their crate: 8875 passed, 97 failed in 16 programs. The 97 need the tools that CI installs (knip, oxlint, ripgrep, Ruff, Prettier). With the tools of `.github/actions/parity-tools` all 16 programs pass.
- The tests of the areas touched (Java, PHP, Python, C and C++, links, Dockerfiles, shell, Kotlin, proto, hooks, tools) once more with the tools of CI: 56 programs, all pass.
- `cargo check --no-default-features --bin rasp --tests`, typos 1.53.0, `scripts/licenses.py --check`: clean.
- `scripts/test-install-sh.sh sh bash` with a stand-in for curl that serves release 0.1.6: 42 passed. zsh and fish are not installed here; CI runs them.
- Each new test 30 times with four endless loops beside it: no failure (before small rewrites that clippy asked for; the full run came after them, and tests/odd_folders.rs ran 30 times again at the end). `scripts/test-install-sh.sh sh` and `scripts/check-recipes.sh` 30 times, four at a time: no failure.
- As a user that is not root: tests/honest_files.rs (26), tests/unprepared_system.rs, tests/odd_folders.rs and tests/dumb_terminal.rs pass. In tests/lsp.rs two tests failed for that user, because it had no cargo; they pass as root with cargo.
- Each new test fails with the binary of main and passes with this one. The unit tests for glibc and for the loader's message test functions that main does not have.

## Tests that ever failed, and why

- The 97 above: tools of CI not installed.
- Two tests of tests/lsp.rs as a user without cargo.
- While being written: the test for PHP (mago resolves links, so the first fix, a link, was replaced by a copy of the files), the test for short paths (a second place, the pipeline, also shortened paths) and the test for the language server (paths of findings were compared in two forms).

## What could not be tried

- macOS, Windows itself, NixOS as a system, a kernel with exFAT, vfat or casefold, real arm64 hardware, a real clock in 1970 or 2040, 64 real cores.
- The build of the Nix flake (CI does it) and the native packages that the brief lists as done.
- `a_path_in_the_wrong_case_names_the_same_file` runs only on macOS and Windows, so CI runs it for the first time. The same commands gave the wanted answers with rasp 0.1.6 for Windows under Wine.

FIX READY 698a61a31dfab2f02da187fe5226e767bb1c4e8d
