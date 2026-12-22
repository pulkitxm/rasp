# Shell parity

Date: 2026-12-22. Formatter: matches, not wired in. Linter: 285 of 292 codes match on every file, not wired in.

Official tools: shfmt 3.15.0, shellcheck 0.12.0.

## Files

14,203 different shell files from 148 projects, at pinned versions, with the `.editorconfig` files the projects ship (62 of them). The files come from 76 Go module archives (`proxy.golang.org`, each tied to a commit) and 72 Ubuntu 24.04 source packages. Some of the projects: Kubernetes, etcd, Consul, Vault, Podman, Moby, Cilium, Gitea, fzf, lazygit, Vitess, Istio, Git, Linux, systemd, Ceph, Samba, QEMU, coreutils, LLVM, Rust, Redis, bash-completion, Zsh.

## Formatter against shfmt 3.15.0

| Options                 | Identical | Both refuse, same position | Not UTF-8, left alone | Different |
| ----------------------- | --------: | -------------------------: | --------------------: | --------: |
| Project `.editorconfig` |    13,989 |                        194 |                     9 |        11 |
| `-i 4 -ci`              |    13,985 |                        194 |                     9 |        15 |
| `-i 2 -bn -sr`          |    13,986 |                        194 |                     9 |        14 |
| `-i 2 -fn`              |    13,991 |                        194 |                     9 |         9 |
| `-bl`                   |    13,989 |                        194 |                     9 |        11 |
| `-s`                    |    13,986 |                        194 |                     9 |        14 |
| `-mn`                   |    13,898 |                        194 |                     9 |       102 |
| `-kp`                   |     8,478 |                        194 |                     9 |     5,522 |
| `-kp -i 4 -bn -ci`      |    13,275 |                        194 |                     9 |       725 |

shfmt marks `-kp` as deprecated. Its second run changes its own output on nearly all of those files.

No panic. No file that shfmt refuses is accepted. Every file listed as different falls into one of the bugs below.

The 7,739 string literals in shfmt's own tests also go through both tools as `bash`, `posix`, `mksh`, `bats` and `zsh`, and with the option sets above. Without `-kp`, at most 9 per run differ.

## Differences with project options, by cause

| Cause                                                  | Files |
| ------------------------------------------------------ | ----: |
| A dollar sign before backquotes becomes the process id |     6 |
| Tabs added after a continued line inside `<<-`         |     2 |
| `<< -EOF` becomes `<<-EOF`                             |     1 |
| Backslashes in backquotes read wrong at a buffer edge  |     1 |
| A blank line that the second run removes               |     1 |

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

## Linter against shellcheck 0.12.0

shellcheck is GPL-3.0, so its source, tests and message texts are not read. The checks are written from its public documentation, the shell manuals, and by running the official binary on small examples. The messages are our own.

The official binary runs on each of the 14,203 files with `--norc`. It reports 211,131 findings with 318 different codes in 10,724 files. A finding counts as the same when code, line and column are the same.

| Result               | Codes |
| -------------------- | ----: |
| Same on every file   |   285 |
| Some findings differ |     7 |
| Not written yet      |     0 |

Findings of the official tool: 210,003. Same: 209,999 (99.998 %). Extra: 12. Files with the same findings: 14,058 of 14,070.

The codes that differ, and the largest ones:

| Code   | Official |    Same | Missing | Extra |
| ------ | -------: | ------: | ------: | ----: |
| SC2034 |   11,724 |  11,723 |       1 |     1 |
| SC2128 |      341 |     341 |       0 |     4 |
| SC3037 |      289 |     287 |       2 |     0 |
| SC2320 |       68 |      68 |       0 |     1 |
| SC2102 |       39 |      39 |       0 |     5 |
| SC2183 |       19 |      19 |       0 |     1 |
| SC2079 |        2 |       1 |       1 |     0 |
| SC2086 |  130,843 | 130,843 |       0 |     0 |
| SC2016 |    9,536 |   9,536 |       0 |     0 |
| SC1091 |    7,698 |   7,698 |       0 |     0 |
| SC2006 |    6,404 |   6,404 |       0 |     0 |
| SC2154 |    4,505 |   4,505 |       0 |     0 |
| SC2046 |    4,171 |   4,171 |       0 |     0 |
| SC2329 |    3,670 |   3,670 |       0 |     0 |
| SC2155 |    2,470 |   2,470 |       0 |     0 |
| SC2003 |    2,186 |   2,186 |       0 |     0 |
| SC3043 |    1,818 |   1,818 |       0 |     0 |
| SC2004 |    1,814 |   1,814 |       0 |     0 |
| SC2181 |    1,524 |   1,524 |       0 |     0 |
| SC2268 |    1,361 |   1,361 |       0 |     0 |
| SC2162 |    1,017 |   1,017 |       0 |     0 |
| SC2164 |    1,009 |   1,009 |       0 |     0 |

Flaws of the official tool found on the way:

- After `{ a; } # shellcheck disable=SC2086` (any compound command with such a comment on its last line) it stops reading and says nothing about the rest of the file.

Of the 318 codes, 292 appear in the files that both tools can read. The counts leave out 133 files: 35 where the official binary needs more than 5 GB of memory or 40 seconds, mostly large `configure` scripts, and 98 it cannot read. rasp-shell cannot read 8 more yet.

All files take 4.9 s with four threads.

## Safety

Each file is formatted, the output is parsed again, and its syntax tree is compared with the one before. A difference, a syntax error or an output that does not settle leaves the file as it was, with a message.

## Speed

Same 14,194 files (76 MB), one thread:

| Files              | shfmt | rasp-shell |
| ------------------ | ----: | ---------: |
| Already formatted  | 2.9 s |      1.9 s |
| As in the projects | 3.0 s |      4.4 s |

rasp-shell formats a file that changes twice and compares the trees, shfmt formats it once.

## Size

Not measured yet.

## Next

1. Size.
2. The last differences, then the codes that never appear in these files, compared on changed copies of them.
3. Replacements for the codes where the official tool offers one.
4. The 133 files the official tool cannot read, and `.shellcheckrc`.
5. Wire both into rasp when every file matches.
