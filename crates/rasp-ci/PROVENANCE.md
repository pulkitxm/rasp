# Where the Dockerfile rules come from

rasp-ci is MIT. hadolint and ShellCheck are GPL-3.0, so nothing here may come from their source code. This file names the public source of every Dockerfile rule and of every list of words that a rule uses.

The sources are:

- **Reference**: the [Dockerfile reference](https://docs.docker.com/reference/dockerfile/) and the [build checks](https://docs.docker.com/reference/build-checks/) of Docker.
- **Messages**: the text that the released hadolint 2.16.1 program prints for a finding, and its `--help`. rasp uses them to learn what a rule is about. Its own messages are written for rasp.
- **Output**: whether the released hadolint 2.16.1 program reports a rule for a given Dockerfile. `tests/docker_words.rs` asks it again about every word in `tests/fixtures/docker/words.txt`, those it reports and those it does not, and compares the answers with rasp. The words to ask about come from the manuals of the programs, not from hadolint.
- **Help**: the `--help` text and the manual of the program that a rule is about, such as `pip install --help`.

Lists of words are sorted, so their order carries nothing over from another project.

## Deleted lists

A review found that three lists matched hadolint's source: the options of pip that take a value were in the same order as in its file for DL3013, the version operators of pip followed its order, and the options of dnf in DL3041 were its list without one entry. All three were deleted. `src/docker/rules/options.rs` is written from the help texts instead, and `tests/data/options.tsv` records the first and last version whose help names each option. `parity/options.py` makes that file from saved help texts:

```sh
mkdir help
pip install --help > help/pip-26.3.1.txt
dnf install --help > help/dnf-4.14.0.txt
python3 crates/rasp-ci/parity/options.py help > crates/rasp-ci/tests/data/options.tsv
```

The recorded versions of pip are 9.0.3, 10.0.1, 18.1, 19.3.1, 20.0.2, 20.3.4, 21.3.1, 22.3.1, 23.3.2, 24.0, 24.3.1, 25.3 and 26.3.1, and of dnf 4.14.0. The tests in `options.rs` run the installed pip and dnf and compare their help with the lists.

The other lists were then traced one by one. Two lists of archive names and the text that stood for the output of a command had no public source, so they were written again from the output of the program, as named below. The two archive lists are now one, which also finds DL3010 for `.lz`, `.tZ`, `.tb2`, `.tbz`, `.tbz2`, `.tlz` and `.tpz`.

## Rules

| Rule   | What it checks was learned from                       | Words it uses                                                                                                                            |
| ------ | ----------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| DL1000 | Reference: the syntax of every instruction            | flags of `COPY`, `ADD`, `HEALTHCHECK` and `RUN --mount`: Reference                                                                       |
| DL1001 | Messages, Output                                      | none                                                                                                                                     |
| DL3000 | Reference: `WORKDIR`, Messages                        | none                                                                                                                                     |
| DL3001 | Messages, which name the commands                     | commands: Messages; Output shows that `ifconfig` is named and not reported                                                               |
| DL3002 | Messages, Output                                      | `root` and `0`: the superuser of POSIX systems                                                                                           |
| DL3003 | Messages                                              | none                                                                                                                                     |
| DL3004 | Messages                                              | none                                                                                                                                     |
| DL3006 | Messages, Output                                      | `scratch`: Reference                                                                                                                     |
| DL3007 | Messages                                              | none                                                                                                                                     |
| DL3008 | Messages, Output                                      | options with a value: Output for the options in the manual of apt-get                                                                    |
| DL3009 | Messages, Output                                      | folders: the manual of apt-get; `dist-clean`: the manual, Output                                                                         |
| DL3010 | Reference: `ADD` unpacks archives, Output             | endings: Output for the endings in the manual of GNU tar; programs: Output for the programs of gzip, bzip2, xz, ncompress, unzip and tar |
| DL3011 | Messages, which name the range                        | none                                                                                                                                     |
| DL3012 | Reference: `HEALTHCHECK`                              | none                                                                                                                                     |
| DL3013 | Messages, Output                                      | options: Help; version operators: PEP 440, Output; version control schemes: the pip documentation on VCS support, Output                 |
| DL3014 | Messages, Output                                      | options: the manual of apt-get, Output                                                                                                   |
| DL3015 | Messages                                              | option and setting: the manual of apt-get                                                                                                |
| DL3016 | Messages, Output                                      | options with a value: Output for the settings in the npm documentation; archive endings and folders: `npm help install`                  |
| DL3018 | Messages, Output                                      | options with a value: Output for the options in `apk add --help`                                                                         |
| DL3019 | Messages                                              | folder: Messages                                                                                                                         |
| DL3020 | Reference: `ADD`, Output                              | endings: the same list as DL3010                                                                                                         |
| DL3021 | Reference: `COPY` with several sources                | none                                                                                                                                     |
| DL3022 | Reference: `COPY --from`, Output                      | none                                                                                                                                     |
| DL3023 | Reference: `COPY --from`                              | none                                                                                                                                     |
| DL3024 | Build check `DuplicateStageName`                      | none                                                                                                                                     |
| DL3025 | Build check `JSONArgsRecommended`                     | none                                                                                                                                     |
| DL3026 | `--trusted-registry` in the `--help`, Output          | `docker.io`: the default registry of Docker                                                                                              |
| DL3027 | Messages                                              | none                                                                                                                                     |
| DL3028 | Messages, Output                                      | verbs: `gem help install`, Output                                                                                                        |
| DL3029 | Build check `FromPlatformFlagConstDisallowed`, Output | variables: Reference, automatic platform arguments                                                                                       |
| DL3030 | Messages, Output                                      | verbs and options: the manual of yum, Output                                                                                             |
| DL3032 | Messages                                              | folder: the manual of yum, Output                                                                                                        |
| DL3033 | Messages, Output                                      | the shape of a version: RPM package names, `name-version-release`                                                                        |
| DL3034 | Messages, Output                                      | verbs and options: `zypper help`, Output                                                                                                 |
| DL3035 | Messages                                              | verbs: `zypper help`                                                                                                                     |
| DL3036 | Messages, Output                                      | verbs: `zypper help`, Output                                                                                                             |
| DL3037 | Messages, Output                                      | operators: `zypper help install`                                                                                                         |
| DL3038 | Messages, Output                                      | verbs and options: Help, Output                                                                                                          |
| DL3040 | Messages, Output                                      | verbs: `dnf --help`; folder: Output                                                                                                      |
| DL3041 | Messages, Output                                      | options with a value: Help; the shape of a version: as for DL3033                                                                        |
| DL3042 | Messages, Output                                      | option, variable and folder: the pip documentation on caching, Output                                                                    |
| DL3043 | Reference: `ONBUILD` limits                           | instructions: Reference                                                                                                                  |
| DL3044 | Reference: environment replacement, Messages          | none                                                                                                                                     |
| DL3045 | Reference: `COPY` and `WORKDIR`, Output               | none                                                                                                                                     |
| DL3046 | Messages, Output                                      | options: the manual of useradd; the length of a high id: Output                                                                          |
| DL3047 | Messages, Output                                      | options: Output for the options in the manual of wget                                                                                    |
| DL3048 | Docker's guidelines for the keys of object labels     | reserved prefixes: the same page                                                                                                         |
| DL3049 | `--require-label` in the `--help`, Output             | none                                                                                                                                     |
| DL3050 | `--strict-labels` in the `--help`                     | none                                                                                                                                     |
| DL3051 | Output                                                | none                                                                                                                                     |
| DL3052 | Output                                                | RFC 3986                                                                                                                                 |
| DL3053 | Output                                                | RFC 3339                                                                                                                                 |
| DL3054 | Output                                                | the SPDX license list, see `NOTICE`                                                                                                      |
| DL3055 | Output                                                | the lengths of a git hash                                                                                                                |
| DL3056 | Output                                                | Semantic Versioning 2.0.0                                                                                                                |
| DL3057 | Reference: `HEALTHCHECK`, Output                      | none                                                                                                                                     |
| DL3058 | Output                                                | RFC 5322                                                                                                                                 |
| DL3059 | Messages, Output                                      | none                                                                                                                                     |
| DL3060 | Messages, Output                                      | verbs: `yarn help`                                                                                                                       |
| DL3061 | Reference: `ARG` before `FROM`                        | none                                                                                                                                     |
| DL3062 | Messages, Output                                      | verbs: `go help`, Output                                                                                                                 |
| DL3063 | Build check `ReservedStageName`                       | names: the same page                                                                                                                     |
| DL3064 | Build check `SecretsUsedInArgOrEnv`, Output           | parts of names: Output for the names of common secrets                                                                                   |
| DL3065 | Build check `RedundantTargetPlatform`                 | variable: Reference                                                                                                                      |
| DL3066 | Messages, Output                                      | none                                                                                                                                     |
| DL3067 | Output                                                | none                                                                                                                                     |
| DL3068 | Output                                                | verbs and options: `pecl help install`, Output                                                                                           |
| DL3069 | Output                                                | verbs: `composer list`, Output                                                                                                           |
| DL4000 | Build check `MaintainerDeprecated`                    | none                                                                                                                                     |
| DL4001 | Messages                                              | none                                                                                                                                     |
| DL4003 | Reference: `CMD`                                      | none                                                                                                                                     |
| DL4004 | Reference: `ENTRYPOINT`                               | none                                                                                                                                     |
| DL4005 | Reference: `SHELL`, Messages                          | none                                                                                                                                     |
| DL4006 | Messages, Output                                      | shells: Output for the shells of common distributions                                                                                    |

## Code that several rules share

| File                            | Source                                                                                                                                                                                                           |
| ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `parser.rs`, `cursor.rs`        | Reference. Where the reference leaves the place of an error open, Output                                                                                                                                         |
| `json.rs`, `pairs.rs`, `ast.rs` | Reference: exec form, `ENV` and `LABEL`                                                                                                                                                                          |
| `mounts.rs`                     | Reference: the tables of `RUN --mount`, `--network` and `--security`                                                                                                                                             |
| `config.rs`, `pragma.rs`        | the documented configuration file, environment variables and comments of hadolint, and its `--help`                                                                                                              |
| `stage.rs`                      | Reference: multi-stage builds, Output                                                                                                                                                                            |
| `licenses.rs`                   | the SPDX license list, see `NOTICE`                                                                                                                                                                              |
| `script/`                       | the Bash Reference Manual and the shell grammar of POSIX. Which command wrappers count, and where an unreadable script ends, comes from Output                                                                   |
| `scripts.rs`                    | proxy variables: Reference, predefined `ARG`s. Excluded shellcheck codes, shells and first lines of a heredoc: Output, by comparing its shellcheck findings with those of the released shellcheck 0.12.0 program |
