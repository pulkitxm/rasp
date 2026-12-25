# Notes on the macOS benchmark findings

Decisions made while fixing what the macOS benchmark of 19 public repositories found (`eval/results/sweeps/macos-2026-12-24`).

## zstd took minutes

- The benchmark ran the version that sent C files to clang-format. The cause was one file, `lib/common/xxhash.h`. clang-format does one run over the whole file for each combination of `#if` branches, here 3,360, and the layout only settles after several passes.
- The C formatter that rasp now has inside did the same runs. It now leaves out the runs that open no new branch, but only for files whose runs would read more than 2,000,000 tokens. All other files go through the same runs as before, so their output cannot change.
- An earlier version of this work split such files into parts and gave the parts to clang-format. It is gone, because rasp no longer starts clang-format.

## Shell scripts

- Both scripts of the benchmark start with `#!/bin/sh` and use bash syntax. shfmt rejects them for the same reason, so the failure stays. The message now says which first line fixes the script.
- A `.sh` file without a first line that names a shell is read as bash, as shfmt does. rasp says nothing about it: the output is what shfmt prints, and a note would appear on every such file.

## GraphQL files with only comments

- Prettier rejects them. rasp leaves them alone with a note, see `DIVERGENCES.md`.

## Start time

- `grep`, `files` and `loc` have their own copy of the parallel folder walk of the `ignore` crate, in `crates/rasp-grep/src/ignore`. The walk of the crate starts all threads at once and lets idle ones sleep for 1 ms at a time, which costs more than reading a small project. The copy starts a thread only when work waits for one. `fmt`, `lint` and the other commands do not use it.
- `files` and `loc` read their arguments without building the description of every other command. The help, the errors and the exit codes are the same.
- On macOS every program loads the system libraries it is linked to before it does anything. A release build of rasp no longer links CoreServices, Foundation, IOKit, libobjc and libiconv. A debug build still links IOKit, because the optimizer has not removed the code for the CPU frequency, so the test does not name IOKit. CoreServices was there for `rasp lint --watch` only, which now looks at the times and sizes of the Python and TOML files every 0.2 to 2 seconds.
- On Windows, `rasp lint` runs itself as a child to write paths with `/`, and waited for the end of the child before it printed anything. `rasp lint --watch` never ends, so it never printed anything there. The new tests found it. The output is now passed on line by line.
- Security and CoreFoundation are still linked. They check TLS certificates against the keychain. Replacing that changes which certificates rasp trusts, and that needs a test on a Mac.
- The start time on macOS has not been measured again. The numbers in the commits come from Linux.
