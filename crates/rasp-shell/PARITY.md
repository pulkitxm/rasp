# Shell parity

Date: 2026-12-26. Official tool: shfmt 3.15.0. `rasp fmt` formats shell scripts with this crate and starts no other program for them.

## Files

31,527 different shell files from 301 Ubuntu 24.04 source packages, with the 71 `.editorconfig` files that the projects ship. Some of the projects: Ansible, Apache, bash, bash-completion, Ceph, coreutils, curl, Git, GlusterFS, HTCondor, libtool, Linux, LLVM, Lynis, MariaDB, neofetch, Node.js, OpenSSL, pacman, Podman, PostgreSQL, QEMU, ReaR, Redis, Rust, Samba, systemd, testssl.sh, ZFS, Zsh.

Both tools ran until their output no longer changed.

## Formatter against shfmt 3.15.0

| Result                                              |  Files |
| --------------------------------------------------- | -----: |
| Identical                                           | 30,643 |
| Both refuse with the same position and message      |    598 |
| Not UTF-8, left alone                               |    167 |
| Reads its own lines, left alone and named           |    100 |
| Different, because shfmt changes what the file does |     19 |

A second run changes none of the 30,662 formatted files. No file is refused by one tool only.

Every fourth file with options:

| Options                       | Identical | Both refuse | Not UTF-8 | Left alone | Different |
| ----------------------------- | --------: | ----------: | --------: | ---------: | --------: |
| `-ln=bash -s`                 |     7,544 |         276 |        39 |         19 |         3 |
| `-ln=bash -mn`                |     7,451 |         276 |        39 |        113 |         2 |
| `-ln=bash -i 2 -bn -ci -sr`   |     7,543 |         276 |        39 |         21 |         2 |
| `-ln=posix -fn -i 4`          |     6,087 |       1,734 |        39 |         18 |         3 |
| `-ln=zsh -bl`                 |     7,460 |         360 |        39 |         19 |         3 |
| `-ln=bash -kp`, up to 68 runs |     7,532 |         276 |        39 |         19 |        15 |

shfmt marks `-kp` as deprecated and changes the padding of its own output again on every run. In 12 of the 15 files it never stops.

The 3,665 inputs in shfmt's own tests also go through both tools as `bash`, `posix`, `mksh`, `bats` and `zsh`, and with the option sets above. All messages are the same.

## Differences with project options, by cause

| Cause                                                  | Files |
| ------------------------------------------------------ | ----: |
| A dollar sign before backquotes becomes the process id |    10 |
| `<< -EOF` becomes `<<-EOF`                             |     4 |
| Tabs added after a continued line inside `<<-`         |     4 |
| Backslashes in backquotes read wrong at a buffer edge  |     1 |

## Scripts that read their own file

A script can read its own text, for example with `tail -n +3 "$0"`, `sed -n '2,20p' "$0"` or `grep '^#' "$0"`, or keep data after `exit` or `exec`. shfmt formats that text too. rasp-shell formats such a script only when the lines that it reads stay the same, and else leaves the file and says so:

- lines that `head`, `tail`, `sed` or `awk` names by number,
- comments at the start of a line, when the command looks for `#`,
- all lines that start in the first column, when it looks for something else,
- everything after a top-level `exit` or `exec`, when the script reads itself or is given `$0`,
- the whole file, when it is read by bytes or its checksum is taken.

Most of the 100 files are copies of `ltmain.sh` from libtool (46) and helper scripts of ZFS (25).

## Meaning, checked with bash

`bash --pretty-print` read the 30,234 files that bash accepts before and after formatting, and printed the same commands. It printed 47 more with another spelling of the same thing, such as `>&6` and `1>&6`, or `[[ -h x ]]` and `[[ -L x ]]`. No script that bash accepts is refused after formatting, except two Zsh scripts.

## Bugs of shfmt 3.15.0

Each one changes the code or is not stable. rasp-shell prints the correct form, or leaves the file as it was and says so.

1. A dollar sign before a backquoted command: `` eval x=$`echo y` `` becomes `eval x=$$(echo y)`, and `$$` is the process id. rasp-shell prints `\$$(echo y)`. Seen in the `configure` scripts of Apache and NetworkManager and in live-build.
2. In a `<<-` body, a line that ends in a backslash is joined with the next one before tabs are removed. shfmt adds tabs to that next line, so they become part of the text. rasp-shell keeps the line as written. Seen in Git `t/lib-rebase.sh` and Redis `utils/install_server.sh`.
3. `cat << -EOF` becomes `cat <<-EOF`, a different operator and a different end word. Seen in devscripts.
4. A run of eight backslashes in a backquoted command gets one too many when it falls on the edge of the 1,024 byte read buffer. The same line with a longer or shorter comment above it is right. Seen in the `configure` script of e2fsprogs.
5. `$((- -x))` becomes `$((--x))`, a decrement. rasp-shell prints `- -x`. With `-mn`, `y - -x` becomes `y--x`.
6. `-s` loses comments when it removes a nested subshell in a command substitution. rasp-shell keeps such a subshell.
7. `-s` turns the translated string `$"\$x"` into `$'$x'`. rasp-shell keeps it.
8. `-mn` turns the Zsh pattern `${x}[[:space:]]` into `$x[[:space:]]`, a subscript. rasp-shell leaves the file. Seen in Zsh `calendar_add`.
9. `function_next_line` and `block_next_line` both set in `.editorconfig`: the output is an empty file. rasp-shell reports an error.
10. A section pattern in `.editorconfig` that is not valid stops shfmt with a panic. rasp-shell reports an error.
11. Not stable: some blank lines and comment indentation around `esac`, `for` loops in a `case` with `-mn`, `<<-` in a long `&&` chain with `-bn`, everything with `-kp`. rasp-shell repeats until the output is stable and prints that.
12. Zsh: `a$((b` with a line `. c` below it, which nothing closes, becomes `a$((b))c`. rasp-shell reports the error.
13. A `function name` with words but no body takes the lines below it into its own line, also a comment. A redirection before a function without a name moves behind it. The end word of a here-document that holds a quoted line break prints the text again. rasp-shell leaves these files. They came up only in damaged scripts.
14. The carriage return at the end of a line is removed also inside of a string or a here-document. rasp-shell leaves a script whose first line has no carriage return and whose strings or here-documents have one. Seen in ksh `hurl.sh`, which sends HTTP requests, and `readcsv.sh`.
15. `((i++))` in a script for `sh` becomes `( (i++))`, and `(i++)` with `-s`. Where `sh` is bash, that is no longer arithmetic. rasp-shell keeps `((` and `))` together when nothing stands between them.

Pieces of these files with random damage, 62,000 in all, go through both tools as well. Every difference is one of the bugs above, and neither tool stops with a panic.

## Safety

Each file is formatted, the output is parsed again, and its syntax tree is compared with the one before. A difference, a syntax error or an output that does not settle leaves the file as it was, with a message. Code nested deeper than 10,000 levels is refused, as shfmt does, without an overflow of the stack. Under a memory limit the stack is smaller, so 625 levels or fewer are read, and the message says so.

## One script, one kind of shell

shfmt does not know `ksh`, and it does not read the comment `# shellcheck shell=bash`. ShellCheck does both. When a script does not parse as the shell that shfmt picks, rasp-shell reads it once more as the shell that ShellCheck picks: the one of that comment, else of the first line, else of the ending of the file. So a script that rasp can lint is not refused by the layout for its kind of shell. A script that shfmt accepts is formatted as shfmt formats it, and a dialect set in the options or in `.editorconfig` always counts.

## Speed

One thread, time of the formatter alone:

| Script                    |  shfmt | rasp-shell |
| ------------------------- | -----: | ---------: |
| 16 KB, already formatted  | 2.2 ms |     2.0 ms |
| 16 KB, not formatted      | 2.2 ms |     2.6 ms |
| 455 KB, already formatted |  26 ms |   22-25 ms |
| 455 KB, not formatted     |  25 ms |      40 ms |

The numbers of shfmt hold its start. rasp-shell formats a file that changes twice and compares the trees, shfmt formats it once.

Both programs on 5,000 scripts (29 MB), 4 cores, no cache:

| Files              |  shfmt | rasp fmt |
| ------------------ | -----: | -------: |
| Already formatted  | 1.44 s |   0.57 s |
| As in the projects | 1.47 s |   1.47 s |

## Origin

| Files                                                                              | Origin                                      |
| ---------------------------------------------------------------------------------- | ------------------------------------------- |
| `lexer.rs`, `parser/`, `printer/`, `simplify.rs`, `token.rs`, `ast.rs`, `error.rs` | Port of shfmt, BSD-3-Clause                 |
| `editorconfig.rs`, `pattern.rs`                                                    | Port of mvdan.cc/editorconfig, BSD-3-Clause |
| `tabwriter.rs`                                                                     | Port of text/tabwriter of Go, BSD-3-Clause  |
| `signature.rs`, `walk.rs`, `self_read.rs`, `pos.rs`, `lang.rs`, `options.rs`       | Written for rasp                            |

Nothing here comes from ShellCheck.
