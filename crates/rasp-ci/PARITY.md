# Parity of rasp-ci

How the built-in linters compare with the official tools. Both linters are linters only: neither actionlint nor hadolint formats files, so this crate never writes one.

| Linter         | Reference         | Status                                                            |
| -------------- | ----------------- | ----------------------------------------------------------------- |
| GitHub Actions | actionlint 1.7.12 | every rule done, identical on every file, runs inside `rasp lint` |
| Dockerfile     | hadolint 2.16.1   | every rule done, identical on every file, runs inside `rasp lint` |

## GitHub Actions

Last run: 2026-12-22. A file counts as identical only when the rule, line, column, end column and message of every finding match, in the same order.

| Input                                                                                                  | Files  | Findings | Identical | Explained by reruns of actionlint | Different |
| ------------------------------------------------------------------------------------------------------ | ------ | -------- | --------- | --------------------------------- | --------- |
| Workflows of 528 public repositories, chosen by stars, commits in `parity/corpus.tsv`, with shellcheck | 8,181  | 15,607   | 8,169     | 12                                | 0         |
| The same workflows without shellcheck                                                                  | 8,181  | 5,117    | 8,171     | 10                                | 0         |
| actionlint's own test data and test projects                                                           | 282    | 731      | 280       | 2                                 | 0         |
| Randomly mutated real workflows, seeds 1 to 3                                                          | 12,000 | 16,755   | 11,891    | 109                               | 0         |

On 108 further repositories that were fetched only after the rules were finished (`parity/holdout.tsv`), all 1,113 workflows are identical without shellcheck, with 584 findings.

10,490 of the findings are shellcheck findings inside `run:` steps. Repositories use their real `actionlint.yaml` files, 35 of them.

`rasp lint` itself was compared with actionlint and shellcheck on the same 8,181 workflows: 8,169 have the same rules, lines and columns, and the other 12 are cases of the bug below. `tests/actions_parity.rs` repeats the comparison on actionlint's own test workflows, which are in `tests/fixtures/actions`.

### Speed and size

All 8,183 workflow files of the checkouts, without shellcheck, on 4 cores. Optimized build without fat LTO.

| Run                                                          | Wall time | CPU time |
| ------------------------------------------------------------ | --------- | -------- |
| rasp-ci, one thread                                          | 5.8 s     | 5.8 s    |
| actionlint, one process for each repository                  | 7.6 s     | 16.6 s   |
| actionlint, one process for each file, as rasp ran it before | 73 s      | 37 s     |

The GitHub Actions linter adds 0.93 MB to a stripped binary that already has `regex` and `globset`, measured with thin LTO. 84 KB of that is data. actionlint is no longer downloaded.

### Proven bugs of actionlint

| Bug                                                                                                                                                                                                                                                                                                                                                                  | Files | Example                                                                                                                    |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----- | -------------------------------------------------------------------------------------------------------------------------- |
| Findings depend on the random order of a Go map. `Visitor.Visit` in `pass.go` loops over `n.Jobs`, a map, so the order of the jobs changes on every run. A local action or reusable workflow is only reported where it is used first, so the reported line, and sometimes the rule, changes from run to run. rasp-ci always takes the jobs in the order of the file. | 16    | `d2l-ai/d2l-zh`, `.github/workflows/ci.yml`: the missing description of `setup_env_vars` is reported at line 31 or line 52 |

The comparison reruns actionlint on such a file up to 40 times. It accepts the file when one run is equal to the output of rasp-ci in full. With many jobs the exact order may never come up, so it also accepts output of the same length that has every finding common to all runs and no finding that no run has.

### Choices

- `pyflakes` is not run on `shell: python` steps. actionlint runs it only when it happens to be installed, so its findings depend on the machine, and rasp never installed it.
- Shell code goes through the `ShellLinter` trait in `src/shell.rs`, so that the shell linter can be plugged in later. The comparison uses the official shellcheck behind that trait.
- `libyaml-safer` was tried first as the YAML parser and dropped. It panics when a block scalar ends the file without a line break, which 73 of the workflows do. The scanner and parser that actionlint itself uses are ported instead.
- actionlint is no longer an external tool, so rasp has no `RASP_ACTIONLINT` variable. shellcheck stays a managed download until the shell linter is ready, and rasp gives it all scripts of a run in batches.
- YAML nested more than 1,000 levels deep is refused with an error.

### Run it

```sh
cargo build -p rasp-ci --example actions
python3 crates/rasp-ci/parity/actions.py CORPUS --actionlint ACTIONLINT --shellcheck SHELLCHECK --ours target/debug/examples/actions --cache reference.jsonl
```

`CORPUS` holds one checkout per repository, each with a `.commit` file that names the pinned commit.

## Dockerfile

hadolint is GPL-3.0, so this linter is written from its public documentation, the Dockerfile reference and the output of the official binary. No source, test or message text of hadolint was read or copied for it: the rule codes, lines, columns and levels are the same, the messages are its own.

Last run: 2026-12-22. A file counts as identical when the rule, line, column and level of every finding match.

| Input                                                                                         | Files  | Findings    | Identical | hadolint crashes | Different |
| --------------------------------------------------------------------------------------------- | ------ | ----------- | --------- | ---------------- | --------- |
| Files named like a Dockerfile in 346 public repositories, commits in `parity/corpus.tsv`      | 7,699  | 25,806      | 7,698     | 1                | 0         |
| The same for 89 more repositories, fetched after the linter was written, `parity/holdout.tsv` | 700    | 2,975       | 700       | 0                | 0         |
| Randomly mutated real Dockerfiles, seeds 601 and 602, not used for any fix                    | 3,000  | not counted | 2,999     | 1                | 0         |
| Random instructions made from Dockerfile syntax, seeds 11 to 13                               | 15,000 | not counted | 14,983    | 10               | 7         |

The first run on the 700 new files had one difference, a wrong count of `-q` in DL3014, which is fixed. The last two rows come from `parity/docker_mutate.py` and `parity/docker_grammar.py`. On its first run the last row had 11 differences; one cause, `COPY --from=1password/op`, was fixed after it. The random instructions found errors that no real file showed, such as unknown `ADD` flags, registries with a slash and `COPY --from` with the number of its own stage. They are fixed and are test cases in `tests/dockerfiles.rs`.

The repositories use their real hadolint config files. `rasp lint` itself was compared on the same 7,699 files: 7,687 are identical, one crashes hadolint, and 11 are Go and Markdown files with names such as `dockerfile.go`, which rasp does not treat as Dockerfiles. `tests/docker_parity.rs` compares three written Dockerfiles that trigger more than 50 rules, and every version of them with one line removed or two lines swapped.

hadolint contains a ShellCheck of its own. rasp gives the scripts to the shellcheck 0.12.0 binary instead. No difference on the real files comes from that.

### Open differences

All of them come from input that no real file of the comparison has.

| Cause                                                                                    | Example                                        |
| ---------------------------------------------------------------------------------------- | ---------------------------------------------- |
| A bracket test without a blank after `[` and without a separator before `then`           | `RUN if [-f ] then (a)fi&cd`                   |
| `!` directly before a command name                                                       | `RUN !cd ""`                                   |
| A file descriptor directly followed by a word                                            | `RUN a&apt-get>&-t install`, `RUN &>&s sudo a` |
| Carriage returns at the start of a heredoc body                                          | `RUN <<E`, then `\r\rsudo a`                   |
| Unfinished heredocs in `COPY` and `RUN`                                                  | `COPY <<E  <<E` without a body                 |
| A shell name alone after the heredoc word                                                | `RUN <<E bash` after `SHELL ["a"]`             |
| A `# syntax=` comment that ends with the escape character between two `RUN` instructions | only rasp-ci reports DL3059                    |
| A no-break space in the path of `SHELL`                                                  |                                                |
| The column of the syntax error after a stray backslash                                   | `HEALTHCHECK NONE\"`                           |

### Speed and size

2,243 Dockerfiles of 70 repositories on 4 cores, two processes at a time.

| Run                                                    | Wall time | CPU time |
| ------------------------------------------------------ | --------- | -------- |
| rasp-ci with the official shellcheck for `RUN` scripts | 20.8 s    | 40.9 s   |
| hadolint                                               | 35.5 s    | 72.1 s   |
| rasp-ci without shellcheck, one thread                 | 0.16 s    | 0.16 s   |

The Dockerfile linter adds 0.32 MB to the binary. hadolint is no longer downloaded.

### Proven bugs of hadolint

hadolint stops with an error and reports nothing for any file of the run. rasp-ci reports the findings of such files.

| Dockerfile                                            | Error of hadolint                                         | Real file                                             |
| ----------------------------------------------------- | --------------------------------------------------------- | ----------------------------------------------------- |
| `FROM a:1 AS b1`, then `FROM b${A}${B}`               | `Data.Text.breakOn: empty input`                          | `dani-garcia/vaultwarden`, `docker/Dockerfile.alpine` |
| `FROM a:1`, then `WORKDIR a`, a path of one character | `Data.Text.Internal.Fusion.Common.index: Index too large` | none                                                  |
| `FROM a:1`, then `COPY []` or `ADD []`                | `Prelude.last: empty list`                                | none                                                  |

## Next

1. The open differences above.
2. Replace the managed shellcheck with the built-in shell linter when it is ready. The interface is `src/shell.rs`.
