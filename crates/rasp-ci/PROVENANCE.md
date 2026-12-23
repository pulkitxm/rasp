# Where the Dockerfile rules come from

rasp-ci is MIT. hadolint and ShellCheck are GPL-3.0, so nothing here may come from their source code. This file names the public source of every Dockerfile rule and of every list of words that a rule uses.

The sources are:

- **Reference**: the [Dockerfile reference](https://docs.docker.com/reference/dockerfile/) and the [build checks](https://docs.docker.com/reference/build-checks/) of Docker.
- **Messages**: the text that the released hadolint 2.16.1 program prints for a finding, and its `--help`. rasp uses them to learn what a rule is about. Its own messages are written for rasp.
- **Output**: whether the released hadolint 2.16.1 program reports a rule for a given Dockerfile. `tests/docker_words.rs` asks it again about every word in `tests/fixtures/docker/words.txt`, those it reports and those it does not, and compares the answers with rasp. The words to ask about come from the manuals of the programs, from the messages, and from other common names of the same kind, such as shells and secrets.
- **README**: the [README of hadolint](https://github.com/hadolint/hadolint#readme), which documents its configuration file, environment variables and comments. It is the manual of the program and holds none of its source code.
- **Help**: the `--help` text and the manual of the program that a rule is about, such as `pip install --help`.

Lists of words whose order does not matter are sorted, so their order carries nothing over from another project. The order matters where a longer word must come before its beginning: in the tables of `mounts.rs` and `parser.rs` and for the operators in `script/`.

## Deleted lists

A review found that three lists matched hadolint's source: the options of pip that take a value were in the same order as in its file for DL3013, the version operators of pip followed its order, and the options of dnf in DL3041 were its list without one entry. All three were deleted. `src/docker/rules/options.rs` is written from the help texts instead, and `tests/data/options.tsv` records the first and last version whose help names each option. `parity/options.py` makes that file from saved help texts:

```sh
mkdir help
pip install --help > help/pip-26.3.1.txt
dnf install --help > help/dnf-4.14.0.txt
python3 crates/rasp-ci/parity/options.py help > crates/rasp-ci/tests/data/options.tsv
```

The recorded versions of pip are 9.0.3, 10.0.1, 18.1, 19.3.1, 20.0.2, 20.3.4, 21.3.1, 22.3.1, 23.3.2, 24.0, 24.3.1, 25.3 and 26.3.1, and of dnf 4.14.0. The tests in `options.rs` run the installed pip and dnf and compare their help with the lists.

The other lists were then traced one by one. These had no public source and were written again from the sources named below: two lists of archive names, the text that stood for the output of a command, the blank characters of `script/`, the characters before a comment, and the end of a command group. An excluded shellcheck code that could never occur was deleted.

## Rules

| Rule   | What it checks was learned from                       | Words it uses                                                                                                                            |
| ------ | ----------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| DL1000 | Reference: the syntax of every instruction | flags of `COPY`, `ADD`, `HEALTHCHECK` and `RUN`: Reference |
| DL1001 | Messages, Output                                      | none                                                                                                                                     |
| DL3000 | Reference: `WORKDIR`, Messages                        | none                                                                                                                                     |
| DL3001 | Messages, which name the commands                     | commands: Messages; Output shows that `ifconfig` is named and not reported                                                               |
| DL3002 | Messages, Output                                      | `root` and `0`: the superuser of POSIX systems                                                                                           |
| DL3003 | Messages, Output | `cd`: the command that changes the folder, POSIX |
| DL3004 | Messages | `sudo`: Messages |
| DL3006 | Messages, Output                                      | `scratch`: Reference                                                                                                                     |
| DL3007 | Messages | `latest`: Messages |
| DL3008 | Messages, Output                                      | options with a value: Output for the options in the manual of apt-get                                                                    |
| DL3009 | Messages, Output                                      | folders: the manual of apt-get; `dist-clean`: the manual, Output                                                                         |
| DL3010 | Reference: `ADD` unpacks archives, Output | endings: the formats that `ADD` unpacks, Reference, with the short names in the manual of GNU tar, as far as Output reports them; programs: Output for the programs of gzip, bzip2, xz, ncompress, unzip and tar; `-x`, `--extract`, `--get`: the manual of tar |
| DL3011 | Messages, which name the range                        | none                                                                                                                                     |
| DL3012 | Reference: `HEALTHCHECK`                              | none                                                                                                                                     |
| DL3013 | Messages, Output | options: Help and the installed pip; version operators: PEP 440, Output; version control schemes: the pip documentation on VCS support, Output; `.whl` and `.tar.gz`: the file formats in the packaging guide of Python; program names (`pip`, `pip3.11`, `python -m pip`, `pipx`): Output |
| DL3014 | Messages, Output                                      | options: the manual of apt-get, Output                                                                                                   |
| DL3015 | Messages                                              | option and setting: the manual of apt-get                                                                                                |
| DL3016 | Messages, Output | options with a value: Output for the settings in the npm documentation; archive endings, folders, `github:`, `gitlab:`, `gist:`, `bitbucket:` and the commit behind `#`: `npm help install` |
| DL3018 | Messages, Output | options with a value: Output for the options in `apk add --help`; version operators: the manual of apk, Output |
| DL3019 | Messages                                              | folder: Messages                                                                                                                         |
| DL3020 | Reference: `ADD`, Output | endings: Output for the endings in the manual of GNU tar; `.zst` and `.tzst`: Reference |
| DL3021 | Reference: `COPY` with several sources                | none                                                                                                                                     |
| DL3022 | Reference: `COPY --from`, Output                      | none                                                                                                                                     |
| DL3023 | Reference: `COPY --from`                              | none                                                                                                                                     |
| DL3024 | Build check `DuplicateStageName`                      | none                                                                                                                                     |
| DL3025 | Build check `JSONArgsRecommended`                     | none                                                                                                                                     |
| DL3026 | `--trusted-registry` in the `--help`, Output          | `docker.io`: the default registry of Docker                                                                                              |
| DL3027 | Messages | `apt`: Messages |
| DL3028 | Messages, Output                                      | verbs: `gem help install`, Output                                                                                                        |
| DL3029 | Build check `FromPlatformFlagConstDisallowed`, Output | variables: Reference, automatic platform arguments                                                                                       |
| DL3030 | Messages, Output                                      | verbs and options: the manual of yum, Output                                                                                             |
| DL3032 | Messages                                              | folder: the manual of yum, Output                                                                                                        |
| DL3033 | Messages, Output | the shape of a version: RPM package names, `name-version-release`; `module`: the manual of yum, Output; `.rpm`: the ending of RPM packages |
| DL3034 | Messages, Output                                      | verbs and options: `zypper help`, Output                                                                                                 |
| DL3035 | Messages                                              | verbs: `zypper help`                                                                                                                     |
| DL3036 | Messages, Output | verbs: `zypper help`, Output; folder: the manual of zypper, Output |
| DL3037 | Messages, Output                                      | operators: `zypper help install`                                                                                                         |
| DL3038 | Messages, Output | verbs and options: Help, Output; `microdnf`: Output |
| DL3040 | Messages, Output | verbs: `dnf --help`; folder: Output; `microdnf`: Output |
| DL3041 | Messages, Output | options with a value: Help; `module` and `group`: `dnf --help`, Output; the shape of a version: as for DL3033; `microdnf`: Output |
| DL3042 | Messages, Output | option, variable and folder: the pip documentation on caching, Output; program names: as for DL3013; `1`, `true`, `yes`, `on`: the pip documentation on configuration, Output |
| DL3043 | Reference: `ONBUILD` limits                           | instructions: Reference                                                                                                                  |
| DL3044 | Reference: environment replacement, Messages          | none                                                                                                                                     |
| DL3045 | Reference: `COPY` and `WORKDIR`, Output               | none                                                                                                                                     |
| DL3046 | Messages, Output                                      | options: the manual of useradd; the length of a high id: Output                                                                          |
| DL3047 | Messages, Output                                      | options: Output for the options in the manual of wget                                                                                    |
| DL3048 | Docker's guidelines for the keys of object labels, Output | reserved prefixes: the same page |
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
| DL3060 | Messages, Output | verbs: `yarn help`; folder: the yarn documentation on its cache, Output |
| DL3061 | Reference: `ARG` before `FROM`                        | none                                                                                                                                     |
| DL3062 | Messages, Output | verbs: `go help`, Output; `@latest` and `tool`: `go help get`, Output |
| DL3063 | Build check `ReservedStageName`                       | names: the same page                                                                                                                     |
| DL3064 | Build check `SecretsUsedInArgOrEnv`, Output | parts of names and the exceptions `_FILE` and `AWS_ACCESS_KEY_ID`: Output for the names of common secrets |
| DL3065 | Build check `RedundantTargetPlatform`                 | variable: Reference                                                                                                                      |
| DL3066 | Messages, Output                                      | none                                                                                                                                     |
| DL3067 | Output                                                | none                                                                                                                                     |
| DL3068 | Output | verbs and options: `pecl help install`, Output; `.tgz`, `http://`, `https://` and variables: Output |
| DL3069 | Output                                                | verbs: `composer list`, Output                                                                                                           |
| DL4000 | Build check `MaintainerDeprecated`                    | none                                                                                                                                     |
| DL4001 | Messages | `curl` and `wget`: Messages |
| DL4003 | Reference: `CMD`                                      | none                                                                                                                                     |
| DL4004 | Reference: `ENTRYPOINT`                               | none                                                                                                                                     |
| DL4005 | Reference: `SHELL`, Messages, Output | `ln` and `/bin/sh`: the command and the path that replace the shell, POSIX |
| DL4006 | Messages, Output                                      | shells: Output for the shells of common distributions                                                                                    |

## Code that several rules share

| File                            | Source                                                                                                                                                                                                           |
| ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `parser.rs`, `cursor.rs`        | Reference. Where the reference leaves the place of an error open, Output                                                                                                                                         |
| `json.rs`, `pairs.rs`, `ast.rs` | Reference: exec form, `ENV` and `LABEL`                                                                                                                                                                          |
| `mounts.rs` | Reference: the tables of `RUN --mount`, `--network` and `--security`. Which options each type takes beyond these tables, such as `src`, `relabel`, `z` and `Z`: Output for every pair of a type and an option |
| `config.rs`, `pragma.rs` | README, `--help` |
| `stage.rs`                      | Reference: multi-stage builds, Output                                                                                                                                                                            |
| `licenses.rs`                   | the SPDX license list, see `NOTICE`                                                                                                                                                                              |
| `script/` | the Bash Reference Manual and the shell grammar of POSIX. Output shows which command wrappers count, which characters beyond ASCII are blanks, what may follow the `}` of a group, and where an unreadable script ends |
| `scripts.rs` | proxy variables: Reference, predefined `ARG`s. Excluded shellcheck codes, shells and first lines of a heredoc: Output, by comparing its shellcheck findings with those of the released shellcheck 0.12.0 program |
| `rules/mod.rs` | the letters that take a value for each program: Help for pip and dnf, the manuals of apt-get, gem, tar, useradd, wget, yum and zypper for the others |
| `rules/catalog.rs` | the level of every rule and which rules are off by default: Output. The messages are written for rasp |
| `mod.rs` | one shellcheck finding for each `RUN`: Output |
| limits | the most bytes, nesting, retries and expansions (`MAX_` constants) are chosen for rasp, so that no file takes too much time or memory |

The program is asked by `tests/docker_words.rs` in the repository, and `parity/options.py` is there too. The published crate leaves both out.
