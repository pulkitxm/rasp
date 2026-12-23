# Shell parity

Date: 2026-12-23. The formatter is used by `rasp fmt`, the linter by `rasp lint` and for the scripts in GitHub workflows. rasp downloads neither shfmt nor ShellCheck.

Official tools: shfmt 3.15.0, ShellCheck 0.12.0.

## Where the code comes from

The parser, the printer and the simplifier are ported from shfmt, which has the BSD-3-Clause licence. Its notice is in `LICENSE-BSD-3-CLAUSE`, in `THIRD-PARTY.md` and in the packages of rasp.

ShellCheck has the GPL-3.0 licence, and rasp is MIT. The linter is written from the documentation of ShellCheck, from the manuals of the shells and tools, and from what the official binary reports for a script. The binary also prints messages, so they were seen. The messages of rasp have their own words. They were compared with the official ones for 242 codes, and the ones that came close were written again.

The lists of names in `src/lint/names.rs` were deleted and built again. For each list, every candidate went through the official binary in a small script, and the list holds the candidates for which the binary acts differently.

| List                                                     | Candidates                                                                                                                                                                                                  |
| -------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Utilities                                                | The utilities of POSIX, editions of 2017 and 2024                                                                                                                                                           |
| Options of `find`, `grep`, `wc`, words of `expr`         | The manuals of GNU findutils, grep and coreutils                                                                                                                                                            |
| Builtins, options of `set`, what only bash has           | The manuals of bash, dash and ksh93                                                                                                                                                                         |
| Shells and commands that take code or run their operands | The command names in the package index of Ubuntu 24.04                                                                                                                                                      |
| Variables that a shell or the system sets                | The 119,908 variable names in the scripts below and the words in the manuals of bash 5.2, dash, ksh93, mksh, zsh, POSIX and others, 172,261 names in all, and 16,971 words in the documentation of bash 5.3 |
| Folders at the start of a path                           | The Filesystem Hierarchy Standard and the folders in the package index of Ubuntu 24.04                                                                                                                      |

Nine of the ten names of the library shFlags, such as `FLAGS_HELP` and `flags_error`, are in no manual that was at hand. They were kept from an earlier version of the list, and only the binary confirms them.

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
  cargo test -p rasp-shell --test corpus -- --nocapture
```

The command prints the counts and the files that differ. It has no time or memory limit, and it counts a file that is not UTF-8 as refused. The tables below come from one run on all files with the same comparison, a limit of 60 seconds and 3 GB for each file, and the position of each refusal. The counts of names and messages above were also measured once.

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

The official binary ran on all 29,190 files with `--norc`. It gave no answer on 137 of them within 60 seconds and 3 GB of memory, which leaves 29,053. A finding counts as the same when code, level, start and end are the same.

| Result                            |   Count |
| --------------------------------- | ------: |
| Same findings                     | 511,954 |
| Only the official tool reports it |      49 |
| Only rasp reports it              |       4 |
| Files with a difference           |      15 |

rasp differs on purpose in all 15 files, because the official tool is wrong there. `tests/cases/lint_ours.txt` has a small script for each reason:

| Finding                    | Project and file                                                                                                                                                             | Reason                                                                                                                                                                                                                                     |
| -------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| SC2086, 27 left out        | ceph `ceph-helpers.sh`, cgit and git `git-subtree.sh`, dkms `dkms.in`, linux `fcnal-test.sh` and `fib_tests.sh`, percona-toolkit `test-env`, resource-agents `VirtualDomain` | The variable is global in one call of a function, and local to the caller or given in front of the call in another. The official tool then takes its value as unknown. rasp joins the values of all calls, and all of them are safe words. |
| SC2086, 3 more             | casper `scripts/casper`                                                                                                                                                      | The value comes from the kernel command line and reaches the function through two calls. The official tool misses it when the call between them was already read with another value.                                                       |
| SC2154, 15 left out        | neovim `update_terminfo.sh`                                                                                                                                                  | The names are the keys of an array made with `readonly -A`, not variables.                                                                                                                                                                 |
| SC2089, SC2090, 4 left out | docker.io `containerd.installer` and `.variables`                                                                                                                            | The finding stands on the name in `export E=...`, which sets the variable and does not read it. The official tool leaves it out in similar scripts, but not in these two.                                                                  |
| SC3057, 2 left out         | apt `test-bug-818628-unreadable-source`                                                                                                                                      | The colon is part of the default text on the second line of `${2-...}`, not a substring.                                                                                                                                                   |
| SC2034, 1 left out         | pacman `util.sh.in`                                                                                                                                                          | `${!v@a}` uses the variable `v`.                                                                                                                                                                                                           |
| SC2164, 1 more             | zfs-linux `zfs_list_001_pos.ksh`                                                                                                                                             | `set -A d "-Hr -o name $T"` is not `set -e`, so a failed `cd` does not end the script.                                                                                                                                                     |

1,999 of the scripts of up to 30,000 bytes, chosen at random, were also compared with Windows line ends. Two differ: the docker.io script `.variables` of the table, and one script with a syntax error, where SC1072 stands one column further to the right.

In code that no file of the projects has, rasp also reports SC2086 when a function sets a variable and then makes it local in only one branch (`N=$1; if a; then local N=2; fi; echo $N`): without the branch, the value of the function is split. The official tool looks only at the value outside the function. The reverse holds as well: when the function sets a safe value itself, as in `h() { y=ok; echo $y; }; y=$1 h`, rasp takes that value and stays silent. When a function that it calls sets a value that has to be quoted, as in `r() { y=$1; }; h() { r "$@"; echo $y; }; y=1 h "$@"`, rasp reports it.

A script that cannot be read is reported even when `# shellcheck disable=all` stands after its first command. The official tool says nothing then.

Rare differences are open in odd code that no file of the projects has:

- `m[{a,b}]=1` is valid for an associative array. The official tool checks the script, and rasp says that it cannot read it.
- When a function runs `declare -g x=1` while its caller hides `x`, rasp takes the new value for the next `$x` in that function. The shell still shows the hidden one. The official tool does the same, but not when the function itself has set `x` before, as in `f() { x=$1; declare -g x=1; echo $x; }`: there it reports SC2086, and rasp does not. `declare -g x+=b` behind a local starts from the local in both tools, and the shell starts from the global.
- `let i=i+1; # next` is formatted by shfmt to `let i=i+1 # next`, which shfmt cannot read again. rasp leaves the file as it was, with a message.

Flaws of the official tool found on the way:

- After `{ a; } # shellcheck disable=SC2086` (a compound command with such a comment on its last line) it reports a syntax error and checks nothing else, although bash accepts the script. rasp does the same.
- ``[[ $a =~ `c` ]]``, backquotes without double quotes after `=~`, is valid bash. The official tool reports a syntax error and checks nothing else. rasp checks the script.
- `a &>&1`, `a &>|b` and `a= time (b)` are syntax errors in bash, and so is a script whose last line is `if\` or `select\` with a line end after it. The official tool reports no error for them. rasp says that it cannot read the file.
- A script that ends in a backslash with no line end after it, such as `echo a\`, is valid in bash. The official tool reports a syntax error, and so does rasp.

`SHELLCHECK_OPTS` is not read, and rasp says so when it is set. Use `.shellcheckrc`.

### Fixes

The official fixes are meant to be read by a person, and most of them change what a script does. `rasp lint --fix` applies two of them, SC2250 (braces around a variable) and SC2006 (`$( )` for backquotes), and leaves them out where the two forms can differ: `DIVERGENCES.md` has the rules. The other findings are reported and stay for a person.

Proof: 18,600 generated scripts and 1,399 scripts of the projects, with all optional checks on. Scripts that install, build, test or configure something were left out, and the sandbox had no network. The fixes changed 15,636 of them. Each of those ran before and after with bash, dash, mksh, zsh and ksh93. 74 of these 78,180 runs did not end within 3 seconds and are not counted, which leaves 78,106. The output, the exit code and the files were compared. No generated script changed. Three scripts of the projects gave another result, because they print random numbers or names of temporary files. In 43 scripts only the error text differed. One run of a generated script gave another result each time, also before the fix. The ones that were read had two commands of one pipeline that wrote at the same time, or a shell that quoted the changed line. Numbers in the error text, such as line numbers, were not compared. The generator was extended after each review that found a gap, so it covers the gaps that are known.

A script that does not parse after the fixes stays as it was, with a message.

## Scripts in other files

rasp also checks scripts in Makefiles, `package.json`, GitLab CI and CircleCI files, `action.yml` and Markdown. The official tool does not read these files, so a separate program took the scripts out of them and gave them to it. The findings were then compared by code and place. Both tools got the same stand-in for text from a template, so these numbers do not show whether that stand-in is right.

| Files                                          | Scripts | Same | Missing | Extra | Reason for the differences                                                     |
| ---------------------------------------------- | ------: | ---: | ------: | ----: | ------------------------------------------------------------------------------ |
| 271 GitLab CI and CircleCI files               |   1,243 |  820 |      94 |     2 | Windows shells, text kept for a later step in `$BASH_ENV`, and an escaped `<<` |
| 500 Makefiles, chosen at random from 3,076     |   4,976 |  587 |       1 |     1 | One finding that the comparison counted under two spellings of its line        |
| 605 `package.json`                             |     540 |   13 |       0 |     0 |                                                                                |
| 62 Markdown files with `#!`, chosen from 1,405 |      32 |   28 |       0 |     0 |                                                                                |

The code blocks were also compared with pandoc, a CommonMark reader: of 10,880 fenced blocks in 1,401 Markdown files, with a shebang and a marker added to each, rasp finds 10,877. The other three stand in HTML comments. It also finds 19 that pandoc does not, in three files.

What rasp leaves out in these files:

- SC1090, SC1091, SC1128, SC2153 and SC2154, because variables and files come from the outside, and SC2034 in GitLab CI files, where another job can use the variable.
- Findings that touch text from a template, and checks that need to know that text.
- A script that cannot be read because of text from a template.
- SC2016 after text from a template on the same line, because the unknown program can be one that reads `$1` itself, such as `awk`.
- Markdown blocks without a shebang. In 2,500 such blocks marked as shell, 829 show a prompt and 152 cannot be read. Many of the findings in the rest point at placeholders, tables or the output of a program.
- Nix and Helm files. Their templates can put in any code, so a script is only known after the template has run.
- SC2164 for a `cd` at the end of a script, because the step then fails with it.
- Makefiles with `.RECIPEPREFIX` or lines that start with `!`, recipes with a conditional inside them under `.ONESHELL`, and targets whose own `SHELL` is not a shell that rasp knows.
- Jobs in CI files that run on Windows. rasp knows them by their tags, their image, or by their name when they have no image.
- Markdown blocks inside a `>` quote.
- A `package.json` or `action.yml` that cannot be read, because nothing can run its scripts.
- Dockerfiles. hadolint already reports these codes for `RUN`.
- YAML and JSON files nested more than 1,000 levels, also through anchors, and files that repeat too much text through anchors, `extends` or `!reference`. rasp reports such a file as not checked.
- `!reference`, `extends`, orbs and conditional steps nested more than 20 levels deep are not followed.
- Windows batch lines in Makefiles, such as `if exist` and `for %i`.

## Speed

1,000 scripts chosen at random from the 29,053 that the official linter can finish: 143,696 lines, 4.2 MB. Release build with thin LTO, no cache, a machine with 4 cores. Seconds, the median of 11 runs, and one run for ShellCheck:

| Command                                            | 1 thread | 4 threads |
| -------------------------------------------------- | -------: | --------: |
| `rasp lint .`                                      |    0.844 |     0.325 |
| `rasp fmt --check .`                               |    0.316 |     0.115 |
| `shfmt -l .`                                       |    0.154 |     0.155 |
| `xargs -n 10 -P <threads> shellcheck -f gcc <list` |     57.2 |      18.7 |

Both rasp commands together take 1/49 of the time of both official tools with one thread and 1/43 with four. shfmt alone is faster than `rasp fmt` with one thread, because rasp formats the result again to be sure that it is stable and means the same.
