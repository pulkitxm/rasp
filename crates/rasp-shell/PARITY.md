# Shell parity

Date: 2026-12-22. Formatter: matches, used by `rasp fmt`. Linter: every code found in the files matches on every file, used by `rasp lint` and for the scripts in GitHub workflows. rasp downloads neither shfmt nor shellcheck any more.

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
| Same on every file   |   318 |
| Some findings differ |     0 |
| Not written yet      |     0 |

Findings of the official tool: 211,106. Same: 211,106 (100.0 %). Extra: 0. Files with the same findings: 14,168 of 14,168.

The codes that differ, and the largest ones:

| Code   | Official |    Same | Missing | Extra |
| ------ | -------: | ------: | ------: | ----: |
| SC2086 |  130,922 | 130,922 |       0 |     0 |
| SC2034 |   11,788 |  11,788 |       0 |     0 |
| SC2016 |    9,579 |   9,579 |       0 |     0 |
| SC1091 |    7,702 |   7,702 |       0 |     0 |
| SC2006 |    6,434 |   6,434 |       0 |     0 |
| SC2154 |    4,520 |   4,520 |       0 |     0 |
| SC2046 |    4,179 |   4,179 |       0 |     0 |
| SC2329 |    3,678 |   3,678 |       0 |     0 |
| SC2155 |    2,471 |   2,471 |       0 |     0 |
| SC2003 |    2,187 |   2,187 |       0 |     0 |
| SC3043 |    1,818 |   1,818 |       0 |     0 |
| SC2004 |    1,816 |   1,816 |       0 |     0 |
| SC2181 |    1,524 |   1,524 |       0 |     0 |
| SC2268 |    1,362 |   1,362 |       0 |     0 |
| SC2162 |    1,017 |   1,017 |       0 |     0 |

Flaws of the official tool found on the way:

- After `{ a; } # shellcheck disable=SC2086` (any compound command with such a comment on its last line) it stops reading and says nothing about the rest of the file.
- ``[[ $a =~ `c` ]]``, backquotes without double quotes after `=~`, is valid bash. The official tool reports a syntax error and checks nothing else. rasp checks the script.
- `$a > a` runs the command named in `a` and writes the file `a`. The official tool reports SC2094 (the same file is read and written) because the names are equal. rasp does not. One file has this: `Configure` of perl writes a file `tr` with a here-document that holds `$tr`.

The table leaves out 35 large files, mostly `configure` scripts, where the official binary needs more than 5 GB of memory or 40 seconds. They are checked apart, with 14 GB and up to 10 minutes:

- 14 of them get an answer. All 14 have the same findings.
- 21 of them end without an answer. They are compared with the data-flow analysis turned off (`extended-analysis=false`). 20 have the same findings. `Configure` of perl has 4 findings fewer in rasp: the SC2094 flaw above.

Files with a syntax error are compared too, with the errors both tools report.

Files given together: when a script sources another file of the same call, the official tool reads that file too. 2,378 files that source something were checked together with the files they may source (5.7 files in each call on average): 0 differ. In 11 more the official binary ran out of memory or time.

The 12 optional checks (`enable=`, off by default) are written too. With all of them on, 14,163 of 14,168 files are the same, and 8 of 687,752 findings differ (5 missing, 3 extra).

Large inputs: 124 odd shapes (long lists, deep nesting, unclosed quotes and brackets) with 16,000 repeats each take less than a second. More than 2,000,000 damaged pieces of the files, read as sh, bash, ksh, mksh, bats and zsh, gave no crash, no slow case and no formatting that changes on a second run.

Speed: 1,000 files picked at random, one thread, idle machine: shellcheck needs 40.8 s (20 files in each call), rasp-shell 1.1 s, with the same findings. All 14,203 files, with the 35 large ones, take rasp-shell 31 s with one thread and 8 s with four.

Fixes: 7,031 files have findings with a fix. All fixes applied, rasp writes the same bytes as the official tool on 6,888 of them. The other 143 are left different on purpose, because the official fix changes or breaks the script: 46 of them parse before the official fix and do not parse after it. No file stops parsing after the fixes of rasp. The causes:

- `` `(cd a; pwd)` `` becomes `$((cd a; pwd))`, which starts an arithmetic expression. rasp writes `$( (cd a; pwd))`.
- In backquotes with a backslash (`` `echo \`ls\`` ``, or a line that ends in a backslash) the official tool puts quotes and brackets some characters away from the right place. rasp puts them in the right place.
- `` `echo \$a` `` and `$(echo \$a)` mean different things. rasp reports SC2006 and leaves the backquotes.
- `` `ls # all` `` becomes `$(ls # all)`, where the comment hides the bracket. rasp reports SC2006 and leaves the backquotes.
- `cp -rp a b` becomes `cp -R a b`, without the `-p`. 48 of the 187 fixes for SC2336 lose a flag like this. rasp writes `cp -Rp a b`.
- `[ a ] &` at the end of a line or before `done` becomes `[ a ] &&`, which joins the next line or breaks the script. rasp reports SC2265 without a fix there.

As a last check, `rasp lint --fix` parses a script again after its fixes. If it does not parse any more, the file stays as it was, with a message.

`.shellcheckrc`: 7 projects have one, with 689 files. 687 had the same findings, 1 had one extra SC2320 (fixed since), and 1 got no answer from the official tool.

Rare differences are still open in odd or damaged code that no file of the projects has, for example `declare -p x=1`, `[ \($a \) ]` or `coproc [ a ]`. To find more, random pieces of the files (single functions, or 3 to 50 lines) go through both tools. So far about 340,000 pieces ran and 29 differed. Most causes are fixed. Four are open, three of them only in pieces with a syntax error: the position of the note about a `coproc` block that is never closed, an extra or missing note after a here-document or a quote that is cut off (SC1042, SC1083), and, in valid code, the end of a finding inside a multi-line `alias`. A new check puts every pair of 52 word pieces (`$x`, `*`, `[[:space:]]`, `{a,b}`, quotes and so on) in 57 places of a script. In its first run of 77,000 lines, 1 in 100 differed. Most causes are fixed. In the last random sample of 9,048 lines, 37 differed (1 in 240). What is left are forms like `(( $'\t'{a,b} ))` or `y===$x`, which no file of the projects has.

`SHELLCHECK_OPTS` is not read. Use `.shellcheckrc`.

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

The crate adds 1.7 MB to a program that already has the `regex` crate, as rasp does (release profile of rasp: fat LTO, one codegen unit, stripped). The two binaries that rasp no longer downloads are 3.7 MB (shfmt) and 8.4 MB (shellcheck) on Linux.

## Next

The formatter and the linter are complete and wired in. The rare differences above are what is left.
