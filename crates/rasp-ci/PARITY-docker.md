# Parity of the Dockerfile linter

The reference is the official binary of hadolint 2.16.1. The linter was written from the public documentation of hadolint and Docker and from the output of that binary. No source, test or message text of hadolint or ShellCheck was used.

Last run: 2026-12-22. A file counts as identical when the set of rule, line, column and severity is the same.

| Input                                                                                                    | Files  | Identical | Different | hadolint crashes |
| -------------------------------------------------------------------------------------------------------- | ------ | --------- | --------- | ---------------- |
| Dockerfiles of 346 public repositories, chosen by stars, commits in `parity/corpus.tsv`, with shellcheck | 7,699  | 7,698     | 0         | 1                |
| Dockerfiles of 89 more repositories, fetched after the linter was written                                | 700    | 700       | 0         | 0                |
| Randomly mutated real Dockerfiles, 12 seeds whose earlier differences were studied and fixed             | 20,500 | 20,498    | 2         | 0                |
| Randomly mutated real Dockerfiles, seeds 501 and 502, not used for any fix                               | 3,000  | 2,996     | 4         | 0                |

hadolint reports 23,023 DL findings and 2,782 SC findings on the first set, and 2,757 and 218 on the second. The first run on the second set had one difference, a wrong count of `-q` in DL3014, which is fixed. Repositories use their real hadolint configuration files; 10 of them have one in the root folder.

The mutation script removes, moves, cuts and inserts lines, white space, line endings and symbols. The seeds are 1, 2, 3, 101, 102, 301 and 302 with 1,500 files each, 201 to 205 with 2,000 files each, and 501 and 502 with 1,500 files each.

## Open differences

All of them come from input that no real file of the comparison has.

| Cause                                                                                | Mutated files | Example                                     |
| ------------------------------------------------------------------------------------ | ------------- | ------------------------------------------- |
| A bracket test without a blank after `[` and without a separator before `then`       | 2             | `RUN if [-f ] then (a)fi&cd`                |
| `!` directly before a command name                                                   | 1             | `RUN !cd ""`                                |
| A closed file descriptor directly followed by a word                                 | 1             | `RUN a&apt-get>&-t install`                 |
| Carriage returns at the start of a heredoc body                                      | 1             | `RUN <<E`, then `\r\rsudo a`                |
| `<<` followed only by blanks at the end of the file                                  | 1             | `RUN <<` and two spaces                     |
| A shell name alone after the heredoc word decides about the dialect of the script    | 0             | `RUN <<E bash` after `SHELL ["a"]`          |
| `# syntax=` comment that ends with the escape character between two RUN instructions | 0             | DL3059 is reported by rasp-ci only          |
| `COPY <<` with the name on the next line                                             | 0             | The parse error has another line and column |

## Findings of ShellCheck

hadolint contains a ShellCheck of its own. The comparison gives the scripts to the shellcheck 0.12.0 binary instead. No difference on the real files comes from the version. hadolint reports only the last issue of each RUN instruction, and rasp-ci does the same.

## Proven bugs of hadolint

hadolint stops with an error and reports nothing for the whole run. rasp-ci reports the findings of such files.

| Dockerfile                                            | Error of hadolint                                         | Real file                                             |
| ----------------------------------------------------- | --------------------------------------------------------- | ----------------------------------------------------- |
| `FROM a:1 AS b1`, then `FROM b${A}${B}`               | `Data.Text.breakOn: empty input`                          | `dani-garcia/vaultwarden`, `docker/Dockerfile.alpine` |
| `FROM a:1`, then `WORKDIR a`, a path of one character | `Data.Text.Internal.Fusion.Common.index: Index too large` | none                                                  |
| `FROM a:1`, then `COPY []` or `ADD []`                | `Prelude.last: empty list`                                | none                                                  |

## Speed

The 700 files of the second set on a shared machine with 4 cores, optimized build without LTO.

| Run                                                            | Wall time | CPU time |
| -------------------------------------------------------------- | --------- | -------- |
| rasp-ci, one thread, without shellcheck                        | 0.05 s    | 0.05 s   |
| hadolint, one process for each repository, with its ShellCheck | 24.3 s    | 34.9 s   |

The two rows do not do the same work: hadolint cannot run without ShellCheck. rasp-ci needs 0.41 s for the 7,699 files of the first set.

## Run it

```sh
cargo build --release -p rasp-ci --example docker_lint
python3 crates/rasp-ci/parity/docker_reference.py CORPUS CACHE
SHELLCHECK=shellcheck target/release/examples/docker_lint compare CORPUS CACHE
python3 crates/rasp-ci/parity/docker_mutate.py CORPUS target/release/examples/docker_lint 1500 1
```

## Next

1. The open differences above.
2. Replace the shellcheck binary with the shell linter of rasp when it is ready.
