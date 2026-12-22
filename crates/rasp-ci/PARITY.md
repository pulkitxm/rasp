# Parity of rasp-ci

How the built-in linters compare with the official tools. Both linters are linters only: neither actionlint nor hadolint formats files, so this crate never writes one.

| Linter         | Reference         | Status                                                            |
| -------------- | ----------------- | ----------------------------------------------------------------- |
| GitHub Actions | actionlint 1.7.12 | every rule done, identical on every file, runs inside `rasp lint` |
| Dockerfile     | hadolint 2.16.1   | in progress                                                       |

## GitHub Actions

Last run: 2026-12-22. A file counts as identical only when the rule, line, column, end column and message of every finding match, in the same order.

| Input                                                                                                  | Files  | Findings | Identical | Explained by reruns of actionlint | Different |
| ------------------------------------------------------------------------------------------------------ | ------ | -------- | --------- | --------------------------------- | --------- |
| Workflows of 528 public repositories, chosen by stars, commits in `parity/corpus.tsv`, with shellcheck | 8,181  | 15,607   | 8,169     | 12                                | 0         |
| The same workflows without shellcheck                                                                  | 8,181  | 5,117    | 8,171     | 10                                | 0         |
| actionlint's own test data and test projects                                                           | 282    | 731      | 280       | 2                                 | 0         |
| Randomly mutated real workflows, seeds 1 to 3                                                          | 12,000 | 16,755   | 11,891    | 109                               | 0         |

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

No results yet.

## Next

1. Finish the Dockerfile linter and compare it with hadolint.
2. Wire it into rasp and remove the hadolint download.
