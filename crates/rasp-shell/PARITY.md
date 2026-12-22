# Shell parity

Date: 2026-12-22. The formatter is used by `rasp fmt`, the linter by `rasp lint` and for the scripts in GitHub workflows. rasp downloads neither shfmt nor ShellCheck.

Official tools: shfmt 3.15.0, ShellCheck 0.12.0.

## Where the code comes from

The parser, the printer and the simplifier are ported from shfmt, which has the BSD-3-Clause licence. Its notice is in `LICENSE-BSD-3-CLAUSE`, in `THIRD-PARTY.md` and in the packages of rasp.

ShellCheck has the GPL-3.0 licence, and rasp is MIT. The linter is written from the documentation of ShellCheck, from the manuals of the shells and tools, and from what the official binary reports for a script. The binary also prints messages, so they were seen. The messages of rasp have their own words. They were compared with the official ones for 242 codes, and the ones that came close were written again.

The lists of names in `src/lint/names.rs` were deleted and built again. For each list, every candidate went through the official binary in a small script, and the list holds the candidates for which the binary acts differently.

| List                                                     | Candidates                                                                                                                                                                                                                                                         |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Utilities                                                | The utilities of POSIX, editions of 2017 and 2024                                                                                                                                                                                                                  |
| Options of `find`, `grep`, `wc`, words of `expr`         | The manuals of GNU findutils, grep and coreutils                                                                                                                                                                                                                   |
| Builtins, options of `set`, what only bash has           | The manuals of bash, dash and ksh93                                                                                                                                                                                                                                |
| Shells and commands that take code or run their operands | The command names in the package index of Ubuntu 24.04                                                                                                                                                                                                             |
| Variables that a shell or the system sets                | The variables in the manuals of bash 5.2, dash, ksh93, mksh and zsh, about 2,084 names. 21 members are not in the manual of bash 5.2: names of shFlags, of X11, of the dynamic linker, of Kerberos, of locales and the login, and three that a newer bash may have |
| Folders at the start of a path                           | The Filesystem Hierarchy Standard and the folders in the package index of Ubuntu 24.04                                                                                                                                                                             |

These short lists outside that file were checked against 49,647 command names from the package index of Ubuntu 24.04 and the builtins of bash. The binary acts differently for exactly the names in them:

- commands that may read and write one file in a pipeline (`echo`, `mapfile`, `printf`, `sponge`)
- commands whose status may be lost (`basename`, `dirname`, `echo`, `printf`, `set`, `shopt`), and those that accept a lost status (`:`, `echo`, `true`)
- the shells and interpreters that a first line may name

The signal numbers for `trap` are the ones in POSIX. The variables that `run` sets are the ones that bats 1.10 fills in.

Short lists of operators, `printf` formats and option letters stand next to the checks that use them. They follow the manuals, and the recorded cases in `tests/cases/lint` test them, but they were not built again one name at a time.

## Files

29,190 different shell files from the Ubuntu 24.04 source packages in `tests/cases/projects.txt`, with the `.editorconfig` files that the projects ship.

To repeat a comparison, write the paths of some scripts into a file, one in each line:

```sh
RASP_PARITY_SHFMT=shfmt RASP_PARITY_SHELLCHECK=shellcheck RASP_PARITY_SHELL_FILES=/tmp/files \
  cargo test --release -p rasp-shell --test corpus -- --nocapture
```

## Formatter against shfmt 3.15.0

With the options of each project:

| Result                                                  |  Files |
| ------------------------------------------------------- | -----: |
| Same bytes                                              | 28,562 |
| Both refuse, at the same position                       |    441 |
| Not UTF-8: shfmt reports an error, rasp leaves the file |    161 |
| Different                                               |     26 |

A second run of rasp changes none of the files. No file is refused by one tool only.

The 26 files, by cause:

| Cause                                                  | Files |
| ------------------------------------------------------ | ----: |
| A dollar sign before backquotes becomes the process id |    13 |
| `<< -EOF` becomes `<<-EOF`                             |     4 |
| Tabs added after a continued line inside `<<-`         |     4 |
| A blank line that the second run of shfmt removes      |     3 |
| Backslashes in backquotes read wrong at a buffer edge  |     2 |

### Bugs of shfmt 3.15.0

In these cases rasp prints the form that keeps the meaning:

1. A dollar sign before a backquoted command: `` eval x=$`echo y` `` becomes `eval x=$$(echo y)`, and `$$` is the process id. rasp prints `\$$(echo y)`. Seen in the `configure` scripts of Apache and NetworkManager and in live-build.
2. In a `<<-` body, a line that ends in a backslash is joined with the next one before tabs are removed. shfmt adds tabs to that next line, so they become part of the text. rasp keeps the line as written. Seen in Git `t/lib-rebase.sh` and Redis `utils/install_server.sh`.
3. `cat << -EOF` becomes `cat <<-EOF`, a different operator and a different end word. Seen in devscripts and Ghostscript.
4. A run of backslashes in a backquoted command gets one too many when it falls on the edge of the read buffer. The same line with a longer or shorter comment above it is right. Seen in the `configure` script of e2fsprogs.
5. `$((- -x))` becomes `$((--x))`, a decrement. rasp prints `- -x`. With `-mn`, `y - -x` becomes `y--x`.
6. `-s` turns the translated string `$"\$x"` into `$'$x'`. rasp keeps it.
7. `-mn` turns `${x}[[:space:]]` in a Zsh script into `$x[[:space:]]`, a subscript. rasp leaves the file.
8. `function_next_line` and `block_next_line` both set in `.editorconfig`: the output is empty. rasp reports an error.

`-kp` is marked as deprecated by shfmt, and its output is not stable. rasp repeats until the output is stable and prints that.

Each file is formatted, the output is parsed again, and its syntax tree is compared with the one before. A difference, a syntax error or an output that does not settle leaves the file as it was, with a message.

## Linter against ShellCheck 0.12.0

The official binary ran on 22,107 of the files with `--norc`, and gave no answer on 108 more, within 60 seconds and 3 GB of memory. The other 6,975 files, the largest ones, were not compared. A finding counts as the same when code, level, start and end are the same.

| Result                            |   Count |
| --------------------------------- | ------: |
| Same findings                     | 381,622 |
| Only the official tool reports it |      78 |
| Only rasp reports it              |      71 |
| Files with a difference           |      18 |

These differences are open:

| Project and file                                                                  | Codes                          |
| --------------------------------------------------------------------------------- | ------------------------------ |
| rpm `tests/rpmtests`                                                              | SC2030, 53 at another position |
| neovim `scripts/update_terminfo.sh`                                               | SC2154, 15 missing             |
| casper, drbd-utils, pacemaker, resource-agents                                    | SC2086, 11 extra               |
| openjdk `update_copyright_year.sh`, ubiquity `zsys-setup`                         | SC2086, 3 missing              |
| apt `test-bug-818628-unreadable-source`                                           | SC3057, 2 missing              |
| bind9 `catz/tests.sh`                                                             | SC2235, 2 extra                |
| docker.io `containerd.installer`, smartmontools `cppcheck.sh`                     | SC2089 and SC2090              |
| laptop-mode-tools, wolfSSL in mariadb, `mysql-multi.server.sh`, pacman, zfs-linux | one finding each               |

2,000 of the scripts of up to 30,000 bytes, chosen at random, were also compared with Windows line ends. One differs, in SC2086.

Rare differences are open in odd code that no file of the projects has.

Flaws of the official tool found on the way:

- After `{ a; } # shellcheck disable=SC2086` (a compound command with such a comment on its last line) it reports a syntax error and checks nothing else.
- ``[[ $a =~ `c` ]]``, backquotes without double quotes after `=~`, is valid bash. The official tool reports a syntax error and checks nothing else. rasp checks the script.
- `$a > a` runs the command named in `a` and writes the file `a`. The official tool reports SC2094 (the same file is read and written) because the names are equal. rasp does not.

`SHELLCHECK_OPTS` is not read, and rasp says so when it is set. Use `.shellcheckrc`.

### Fixes

The official fixes are meant to be read by a person, and most of them change what a script does. `rasp lint --fix` applies two of them, SC2250 (braces around a variable) and SC2006 (`$( )` for backquotes), and each only where both forms mean the same: `DIVERGENCES.md` has the rules. The other findings are reported and stay for a person.

Proof: 4,000 generated scripts and 1,399 scripts of the projects, with all optional checks on. Scripts that install, build, test or configure something were left out, and the sandbox had no network. The fixes changed 4,442 of them. Each of those ran before and after in a sandbox with bash, dash, mksh, zsh and ksh93, 22,136 runs in all, and the output, the exit code and the files were compared. No fix changed one of them, apart from four scripts that print random numbers or the names of temporary files. Those gave the same results before and after once the random values were fixed. The error text of the shell may quote the source line, so it can differ.

A script that does not parse after the fixes stays as it was, with a message.
