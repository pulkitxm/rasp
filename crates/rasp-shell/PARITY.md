# Shell parity

Date: 2026-12-22. Formatter: matches, not wired in. Linter: 169 of 281 codes match on every file, not wired in.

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
| Same on every file   |   169 |
| Some findings differ |     4 |
| Not written yet      |   108 |

Findings of the official tool: 206,817. Same: 196,084 (94.8 %). Extra: 35. Files with the same findings: 7,395 of 14,070.

The codes that differ, and the largest ones:

| Code   | Official |    Same | Missing | Extra |
| ------ | -------: | ------: | ------: | ----: |
| SC2086 |  129,341 | 129,322 |      19 |    30 |
| SC3037 |      289 |     287 |       2 |     0 |
| SC2320 |       68 |      68 |       0 |     1 |
| SC2171 |        2 |       2 |       0 |     4 |
| SC2034 |   11,654 |  11,654 |       0 |     0 |
| SC2016 |    9,361 |   9,361 |       0 |     0 |
| SC2006 |    6,369 |   6,369 |       0 |     0 |
| SC2154 |    4,438 |   4,438 |       0 |     0 |
| SC2046 |    4,101 |   4,101 |       0 |     0 |
| SC2329 |    3,553 |   3,553 |       0 |     0 |
| SC2155 |    2,362 |   2,362 |       0 |     0 |
| SC2003 |    2,186 |   2,186 |       0 |     0 |
| SC3043 |    1,814 |   1,814 |       0 |     0 |
| SC2004 |    1,764 |   1,764 |       0 |     0 |
| SC2181 |    1,478 |   1,478 |       0 |     0 |
| SC2268 |    1,361 |   1,361 |       0 |     0 |
| SC2162 |      972 |     972 |       0 |     0 |
| SC2164 |      925 |     925 |       0 |     0 |
| SC2166 |      836 |     836 |       0 |     0 |

Not written yet, with the number of findings: SC1091 (7,681), SC1083 (441), SC2128 (278), SC1007 (260), SC1090 (256), SC2284 (190), SC1017 (132), SC1003 (114), SC2063 (78), SC1087 (64), SC2026 (57), SC2235 (53), SC2043 (45), SC2103 (45), SC1001 (42), SC2178 (42), SC2102 (39), SC1010 (35), SC2060 (34), SC2234 (33), SC2221 (31), SC2097 (29), SC2098 (29), SC2251 (29), SC2327 (29), SC2328 (29), SC2283 (28), SC2220 (27), SC2222 (25), SC2185 (24), SC2294 (24), SC2261 (23), SC2093 (21), SC2217 (20), SC2088 (19), SC2165 (19), SC1078 (18), SC1079 (18), SC1128 (18), SC2197 (18), SC2167 (16), SC2000 (15), SC2062 (15), SC2100 (15), SC2125 (15), SC2061 (14), SC2179 (13), SC2184 (12), SC1112 (10), SC2066 (10), SC2288 (10), SC2210 (9), SC1113 (8), SC2095 (8), SC1035 (7), SC1127 (7), SC2065 (7), SC2291 (7), SC2023 (6), SC2161 (6), SC2186 (6), SC1075 (5), SC1115 (5), SC2157 (5), SC2213 (5), SC2215 (5), SC2216 (5), SC2226 (5), SC1119 (4), SC2032 (4), SC2033 (4), SC1039 (3), SC2041 (3), SC2107 (3), SC2275 (3), SC1110 (2), SC2106 (2), SC2141 (2), SC2214 (2), SC2229 (2), SC2281 (2), SC2323 (2), SC1011 (1), SC1012 (1), SC1037 (1), SC1040 (1), SC1080 (1), SC1101 (1), SC1104 (1), SC1114 (1), SC1118 (1), SC1143 (1), SC2022 (1), SC2067 (1), SC2082 (1), SC2109 (1), SC2123 (1), SC2146 (1), SC2156 (1), SC2211 (1), SC2224 (1), SC2233 (1), SC2256 (1), SC2259 (1), SC2267 (1), SC2287 (1), SC2321 (1), SC2322 (1).

A flaw of the official tool found on the way: after `{ a; } # shellcheck disable=SC2086` (any compound command with such a comment on its last line) it stops reading and says nothing about the rest of the file.

Of the 318 codes, 281 appear in the files that both tools can read. The counts leave out 133 files: 35 where the official binary needs more than 5 GB of memory or 40 seconds, mostly large `configure` scripts, and 98 it cannot read. rasp-shell cannot read 53 files yet.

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
2. The codes that are not written yet, then the ones that differ.
3. Wire both into rasp when every file matches.
