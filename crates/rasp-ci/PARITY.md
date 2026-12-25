# Parity of rasp-ci

How the built-in linters compare with the official tools. Both linters are linters only: neither actionlint nor hadolint formats files, so this crate never writes one.

| Linter         | Reference         | Rules              | Real files of the last run | Identical | Different |
| -------------- | ----------------- | ------------------ | -------------------------- | --------- | --------- |
| GitHub Actions | actionlint 1.7.12 | all but `pyflakes` | 1,446                      | 1,446     | 0         |
| Dockerfile     | hadolint 2.16.1   | all                | 1,114                      | 1,114     | 0         |

Known differences on other input are listed below and in `DIVERGENCES.md` of the repository.

The real files of the last run are those of 132 public Go modules at the versions in `parity/modules.tsv`. `parity/modules.py` downloads them from the Go module proxy, so the run can be repeated without GitHub. The larger runs on GitHub repositories were made on the same day, with the commit `858c2bc`, before the limits, the shared values and the parser changes of this version. They have not been repeated since.

## GitHub Actions

A file counts as identical only when the rule, line, column, end column and message of every finding match, in the same order. actionlint runs without pyflakes.

Last run, 2026-12-23:

| Input                                               | Files | Findings | Identical | Explained by reruns of actionlint | Different |
| --------------------------------------------------- | ----- | -------- | --------- | --------------------------------- | --------- |
| Workflows of the modules, with shellcheck           | 1,446 | 3,255    | 1,446     | 0                                 | 0         |
| The same workflows without shellcheck               | 1,446 | 662      | 1,446     | 0                                 | 0         |
| Randomly mutated workflows of them, seeds 11 and 12 | 5,000 | 7,127    | 4,963     | 37                                | 0         |

Earlier run, commit `858c2bc`:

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

All 8,183 workflow files of the checkouts of the earlier run, two of which are symlinks that the comparison leaves out. Without shellcheck, on 4 cores, commit `858c2bc`, optimized build without fat LTO.

| Run                                                          | Wall time | CPU time |
| ------------------------------------------------------------ | --------- | -------- |
| rasp-ci, one thread                                          | 5.8 s     | 5.8 s    |
| actionlint, one process for each repository                  | 7.6 s     | 16.6 s   |
| actionlint, one process for each file, as rasp ran it before | 73 s      | 37 s     |

The GitHub Actions linter adds 0.93 MB to a stripped binary that already has `regex` and `globset`, measured with thin LTO at `858c2bc`. 84 KB of that is data. The size with the release profile, which uses fat LTO, has not been measured. actionlint is no longer downloaded.

### Proven bugs of actionlint

| Bug                                                                                                                                                                                                                                                                                                                                                                  | Files | Example                                                                                                                    |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----- | -------------------------------------------------------------------------------------------------------------------------- |
| Findings depend on the random order of a Go map. `Visitor.Visit` in `pass.go` loops over `n.Jobs`, a map, so the order of the jobs changes on every run. A local action or reusable workflow is only reported where it is used first, so the reported line, and sometimes the rule, changes from run to run. rasp-ci always takes the jobs in the order of the file. | 16    | `d2l-ai/d2l-zh`, `.github/workflows/ci.yml`: the missing description of `setup_env_vars` is reported at line 31 or line 52 |

The comparison reruns actionlint on such a file up to 40 times. It accepts the file when one run is equal to the output of rasp-ci in full. With many jobs the exact order may never come up, so it also accepts output of the same length that has every finding common to all runs and no finding that no run has.

### Choices

- `pyflakes` is not run on `shell: python` steps. rasp checks these steps with its own Pyflakes rules, see `DIVERGENCES.md`.
- Shell code goes through the `ShellLinter` trait in `src/shell.rs`, so that the shell linter can be plugged in later. The comparison uses the official shellcheck behind that trait.
- `libyaml-safer` was tried first as the YAML parser and dropped. It panics when a block scalar ends the file without a line break, which 73 of the workflows do. The scanner and parser that actionlint itself uses are ported instead.
- actionlint is no longer an external tool, so `RASP_ACTIONLINT` has no effect, and rasp says so when it is set. shellcheck stays a managed download until the shell linter is ready, and rasp gives it all scripts of a run in batches.
- YAML nested more than 200 levels deep is refused with an error.
- The end column can differ by a few columns in lines with zero-width characters, such as joined emoji.
- A byte order mark inside a workflow, not at its start, is an error for actionlint and can pass in rasp-ci.
- The `ignore` patterns of `actionlint.yaml` use the syntax of Go, and patterns that Go refuses are refused, apart from patterns nested about 1,000 levels deep, where rasp counts only the groups. The compiled patterns of one file may take 256 MiB together, and rasp refuses the file when they need more. `parity/patterns.go` writes random patterns with the answers of Go, and the ignored test `random_go_patterns_match_the_same_texts` in `src/actions/project.rs` compares them.

### Run it

```sh
cargo build -p rasp-ci --examples
python3 crates/rasp-ci/parity/modules.py CORPUS
python3 crates/rasp-ci/parity/actions.py CORPUS --actionlint ACTIONLINT --shellcheck SHELLCHECK --ours target/debug/examples/actions --cache reference.jsonl
python3 crates/rasp-ci/parity/mutate.py CORPUS MUTATED --count 2500 --seed 11
```

`CORPUS` can also hold one checkout per repository, each with a `.commit` file that names the pinned commit.

## Dockerfile

hadolint is GPL-3.0, so this linter is written from public documentation, the Dockerfile reference and the output of the official binary. The rule codes, lines, columns and levels are the same, the messages are its own. `PROVENANCE.md` names the source of every rule and every list of words, and the lists that were deleted because they matched hadolint's source.

A file counts as identical when the rule, line, column and level of every finding match.

Last run, 2026-12-23:

| Input                                                            | Files | Findings    | Identical | hadolint crashes | Different |
| ---------------------------------------------------------------- | ----- | ----------- | --------- | ---------------- | --------- |
| Files named like a Dockerfile in the modules                     | 1,114 | 2,704       | 1,114     | 0                | 0         |
| Randomly mutated Dockerfiles of them, seeds 701 and 702          | 2,000 | not counted | 1,999     | 0                | 1         |
| Random instructions made from Dockerfile syntax, seeds 21 and 22 | 8,000 | not counted | 7,988     | 9                | 3         |
| Random `$((` and `((` scripts, rule names only, seeds 31 and 32  | 8,000 | not counted | 7,998     | 0                | 2         |
| Random valid bash scripts, rule names only, seeds 43 and 44      | 6,000 | not counted | 5,891     | 0                | 16        |

hadolint cannot read 93 of the random bash scripts, so they are not compared. Of the 16 that differ, 13 have only extra rules, because hadolint stops at an unusual test and rasp-ci reads on, and 3 miss a rule.

The first run on the 1,114 files had one difference: a dot inside a variable, as in `FROM ${A:-host.io/b}`, was taken for the name of a registry. It is fixed.

```sh
python3 crates/rasp-ci/parity/docker_reference.py CORPUS CACHE HADOLINT
SHELLCHECK=SHELLCHECK target/debug/examples/docker_lint compare CORPUS CACHE
HADOLINT=HADOLINT SHELLCHECK=SHELLCHECK python3 crates/rasp-ci/parity/docker_mutate.py CORPUS target/debug/examples/docker_lint 1000 701
HADOLINT=HADOLINT SHELLCHECK=SHELLCHECK python3 crates/rasp-ci/parity/docker_grammar.py target/debug/examples/docker_lint 4000 21
HADOLINT=HADOLINT SHELLCHECK=SHELLCHECK python3 crates/rasp-ci/parity/docker_arithmetic.py target/debug/examples/docker_lint 4000 31
HADOLINT=HADOLINT SHELLCHECK=SHELLCHECK python3 crates/rasp-ci/parity/docker_shell.py target/debug/examples/docker_lint 3000 43
```

Earlier run, commit `858c2bc`:

| Input                                                                                         | Files  | Findings    | Identical | hadolint crashes | Different |
| --------------------------------------------------------------------------------------------- | ------ | ----------- | --------- | ---------------- | --------- |
| Files named like a Dockerfile in 346 public repositories, commits in `parity/corpus.tsv`      | 7,699  | 25,806      | 7,698     | 1                | 0         |
| The same for 89 more repositories, fetched after the linter was written, `parity/holdout.tsv` | 700    | 2,975       | 700       | 0                | 0         |
| Randomly mutated real Dockerfiles, seeds 601 and 602, not used for any fix                    | 3,000  | not counted | 2,999     | 1                | 0         |
| Random instructions made from Dockerfile syntax, seeds 11 to 13                               | 15,000 | not counted | 14,983    | 10               | 7         |

The first earlier run on the 700 new files had one difference, a wrong count of `-q` in DL3014, which is fixed. The last two rows come from `parity/docker_mutate.py` and `parity/docker_grammar.py`. On its first run the last row had 11 differences; one cause, `COPY --from=1password/op`, was fixed after it. The random instructions found errors that no real file showed, such as unknown `ADD` flags, registries with a slash and `COPY --from` with the number of its own stage. They are fixed and are test cases in `tests/dockerfiles.rs`.

The repositories use their real hadolint config files. `rasp lint` itself was compared on the same 7,699 files: 7,687 are identical, one crashes hadolint, and 11 are Go and Markdown files with names such as `dockerfile.go`, which rasp does not treat as Dockerfiles. `tests/docker_parity.rs` compares three written Dockerfiles that trigger more than 50 rules, and every version of them with one line removed or two lines swapped.

hadolint contains a ShellCheck of its own. rasp gives the scripts to the shellcheck 0.12.0 binary instead. No difference on the real files comes from that.

### Open differences

All of them come from input that no real file of the comparison has.

| Cause                                                                                                    | Example                                           |
| -------------------------------------------------------------------------------------------------------- | ------------------------------------------------- |
| A bracket test without a blank after `[` and without a separator before `then`                           | `RUN if [-f ] then (a)fi&cd`                      |
| `!` directly before a command name                                                                       | `RUN !cd ""`                                      |
| A file descriptor directly followed by a word                                                            | `RUN a&apt-get>&-t install`, `RUN &>&s sudo a`    |
| A redirection that is joined to another one or to `&`                                                    | `RUN a &<& rm -rf b`                              |
| Carriage returns at the start of a heredoc body                                                          | `RUN <<E`, then `\r\rsudo a`                      |
| Unfinished heredocs in `COPY` and `RUN`                                                                  | `COPY <<E  <<E` without a body                    |
| A redirection at the start of the first line of a `RUN` heredoc                                          | `RUN <<E`, then `>x sudo a`: hadolint stops there |
| Shell code that shellcheck cannot parse: rasp-ci also reports the commands it still finds                | `RUN a[b[$(sudo a)]=1`                            |
| A test with too many words: hadolint stops there, rasp-ci reads on                                       | `RUN [ -f a b ]; sudo c`                          |
| `let` or `export` with a value inside the name of a package                                              | `RUN apk add "$(let x=1)"`                        |
| A heredoc with a quoted end word that goes into a pipe: hadolint does not read its body, rasp-ci does    | `RUN <<"EOF" \| sh`                               |
| A heredoc line that starts with the end word and goes on: hadolint stops with an error, rasp-ci reads on | `EOF1=2` inside `<<EOF`                           |
| A `# syntax=` comment that ends with the escape character between two `RUN` instructions                 | only rasp-ci reports DL3059                       |
| A no-break space in the path of `SHELL`                                                                  |                                                   |
| The column of the syntax error after a stray backslash                                                   | `HEALTHCHECK NONE\"`                              |

### Speed and size

2,243 Dockerfiles of 70 repositories on 4 cores, two processes at a time, commit `858c2bc`.

| Run                                                    | Wall time | CPU time |
| ------------------------------------------------------ | --------- | -------- |
| rasp-ci with the official shellcheck for `RUN` scripts | 20.8 s    | 40.9 s   |
| hadolint                                               | 35.5 s    | 72.1 s   |
| rasp-ci without shellcheck, one thread                 | 0.16 s    | 0.16 s   |

The Dockerfile linter adds 0.32 MB to the binary, measured with thin LTO at `858c2bc`, not with the release profile. hadolint is no longer downloaded.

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
