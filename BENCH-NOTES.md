# Benchmark notes

`eval/wide.py` times every rasp command on the pinned public repositories of `eval/repos.toml`, on the whole repository, one package and one file, with a cold and a warm cache, next to the tool it replaces. [The benchmarks page](https://rasp.pulkit.page/benchmarks/) shows the results.

## Results

linux-x64-vm: rasp 0.1.6 at `6df2f6a4b`, 178 repositories in 19 languages, 171,750 timed runs behind 17,175 medians, measured 2026-12-24 to 2026-12-24 on Intel(R) Xeon(R) Processor @ 2.60GHz, Intel(R) Xeon(R) Processor @ 2.30GHz. `python3 eval/wide.py report --markdown wide.md` writes every row, these included.

Whole repository, rasp alone:

| Command         | Repos | Cold median | Warm median | Slowest cold |
| --------------- | ----- | ----------- | ----------- | ------------ |
| check           | 178   | 26 ms       | 16 ms       | 649 ms       |
| deadcode        | 177   | 44 ms       | n/a         | 2.92 s       |
| deadcode-js     | 60    | 113 ms      | n/a         | 3.27 s       |
| deadcode-python | 65    | 39 ms       | n/a         | 1.60 s       |
| doctor          | 173   | 284 ms      | n/a         | 8.04 s       |
| files           | 178   | 14 ms       | n/a         | 280 ms       |
| fmt             | 127   | 195 ms      | 103 ms      | 8.53 s       |
| grep            | 178   | 16 ms       | n/a         | 397 ms       |
| lint            | 121   | 538 ms      | 110 ms      | 8.51 s       |
| loc             | 178   | 27 ms       | n/a         | 533 ms       |
| spell           | 176   | 216 ms      | 49 ms       | 6.53 s       |
| startup         | 178   | 1.7 ms      | n/a         | 12 ms        |

Slower than the tool it replaces: the median speedup, then the number of repositories. Rows with few repositories say little.

| Case                                | Cache | Whole repository | One package | One file    |
| ----------------------------------- | ----- | ---------------- | ----------- | ----------- |
| fmt-php against mago                | cold  | 0.06x (14)       | 0.12x (5)   | 0.33x (16)  |
| fmt-shell against shfmt             | cold  | 0.21x (109)      | 0.24x (3)   | 0.25x (122) |
| lint-sql against sqruff             | cold  | 1.05x (25)       | 0.25x (1)   | 0.83x (25)  |
| lint-sql against sqruff             | warm  | 1.06x (25)       | 0.25x (1)   | 0.82x (25)  |
| fmt-c against clang-format          | cold  | 0.62x (48)       | 0.41x (6)   | 0.33x (54)  |
| fmt-java against google-java-format | cold  | 0.47x (30)       | 0.43x (13)  | 0.34x (32)  |
| lint-php against mago               | cold  | 0.35x (17)       | 0.55x (5)   | 0.51x (17)  |
| lint-php against mago               | warm  | 0.35x (17)       | 0.54x (5)   | 0.52x (17)  |
| lint-oxlint against oxlint          | cold  | 0.48x (117)      | 0.45x (25)  | 0.42x (117) |
| lint-oxlint against oxlint          | warm  | 0.47x (117)      | 0.45x (25)  | 0.43x (117) |
| fmt-dart against dart               | cold  | 0.46x (11)       | 0.49x (5)   | 0.72x (11)  |
| fmt-kotlin against ktlint           | cold  | 0.47x (2)        | 0.47x (1)   | 0.49x (29)  |
| fmt-ruby against rubocop            | cold  | 0.48x (8)        | n/a         | 0.47x (19)  |
| fmt-shell against shfmt             | warm  | 0.60x (109)      | 0.53x (3)   | 0.53x (122) |
| lint-shell against shellcheck       | cold  | 0.86x (107)      | 0.54x (3)   | 0.65x (126) |
| lint-actions against actionlint     | cold  | 0.75x (158)      | n/a         | 0.54x (162) |
| fmt-go against gofmt                | cold  | 3.62x (19)       | n/a         | 0.56x (20)  |
| fmt-go against gofmt                | warm  | 3.62x (19)       | n/a         | 0.57x (20)  |
| fmt-ruff against ruff               | cold  | 0.63x (60)       | 0.61x (2)   | 0.60x (64)  |
| fmt-rust against rustfmt            | cold  | 0.60x (24)       | 0.62x (9)   | 0.61x (26)  |
| fmt-ruff against ruff               | warm  | 0.66x (60)       | 0.64x (2)   | 0.62x (64)  |
| lint-swift against swiftlint        | cold  | 0.74x (28)       | n/a         | 0.68x (29)  |
| lint-swift against swiftlint        | warm  | 0.73x (28)       | n/a         | 0.84x (29)  |
| lint-ruff against ruff              | cold  | 0.79x (65)       | 0.76x (3)   | 0.75x (65)  |
| spell against typos                 | cold  | 1.03x (157)      | 0.83x (76)  | 0.77x (178) |
| spell against typos                 | warm  | 4.31x (157)      | 0.88x (76)  | 0.78x (178) |
| lint-docker against hadolint        | cold  | 0.84x (52)       | n/a         | 0.80x (52)  |
| lint-ruff against ruff              | warm  | 0.84x (65)       | 0.81x (3)   | 0.81x (65)  |
| files against fd                    | none  | 0.81x (178)      | n/a         | n/a         |
| fmt-terraform against terraform     | cold  | 0.86x (1)        | n/a         | 0.82x (2)   |
| loc against tokei                   | none  | 1.46x (178)      | 0.85x (76)  | 0.99x (178) |
| lint-ruby against rubocop           | warm  | 0.92x (10)       | n/a         | 0.95x (19)  |
| grep against rg                     | none  | 0.97x (178)      | 0.96x (76)  | 0.93x (178) |
| lint-ruby against rubocop           | cold  | 0.95x (10)       | n/a         | 0.97x (19)  |
| lint-kotlin against ktlint          | cold  | 0.97x (10)       | 0.96x (3)   | 0.96x (31)  |

## How to repeat it

Build rasp, install the pinned tools, measure and write the tables:

```sh
cargo build --release --locked
python3 eval/wide.py tools
python3 eval/wide.py bench --count 300 --rasp-commit "$(git rev-parse HEAD)"
python3 eval/wide.py report --summary wide.json --markdown wide.md
```

To measure a published rasp, set `RASP_BIN` to its path and give the commit of its tag to `--rasp-commit`.

`bench` skips a repository that already has a result, so a stopped run goes on where it was. On GitHub, `gh workflow run bench.yml -f wide=linux=300/20,macos=60/5,windows=60/6` measures the first 300 repositories on Linux in 20 shards, and 60 each on macOS and Windows.

Each repository gets one file, `eval/results/wide/<runner>/<owner>__<repo>.json`, with its commit, the commit of rasp, the runner, the processor and every single time.

## How it measures

- Two warm-up runs, then ten timed runs. The tools of a comparison take turns.
- For fmt and lint of one language, every tool gets the same list of files. A list that makes any tool take more than 1 s is thinned evenly for all of them, until none does or until start-up is most of the time. Shorter lists favour rasp against tools that start Node, Python, Ruby or Java, so the report shows how many of the listed files were used, and a long list that was cut to fewer than ten files is left out.
- A run over 10 s is stopped and counted, not timed.
- rasp must report that it handled at least 98% of the files it was given. If it did not, or if a tool failed, the repository is left out of that comparison and counted.
- Cold runs of rasp start with an empty user cache folder. A warm run repeats the command on an unchanged tree. A tool without a cache is compared as it is, and the report says so.
- spell, grep, files, loc and deadcode take no list. Each tool walks the repository by its own rules. `rasp spell` skips bundles and generated files that typos reads, so a repository where their numbers of typos differ by more than 2% is left out.
- knip runs without the dependencies of the repository, because nothing of a measured repository is installed. Where it cannot load a config for that reason, the repository is left out.
- rustfmt gets the edition that rasp reads from `Cargo.toml`, and only the files of the most common edition.
- A comparison is also left out when rasp warns that it left the files to the formatter that the build uses, such as ktfmt.
- For the same files, linters do not run the same rules. rasp runs its oxlint rules where ESLint runs the recommended rules of typescript-eslint.
- cargo and go are kept off the path, because clippy and go vet would build the measured repositories.

## Problems found while measuring

- `RASP_NO_CACHE=1` does not turn off every cache. rasp 0.1.6 still reads and writes the ruff cache in `~/.cache/rasp/ruff`: `rasp lint` on the 1,243 Python files of fastapi takes 52 ms on the second run and about 96 ms with that folder removed. `src/cache.rs` on main has not changed there, and `crates/rasp-ruff/src/args.rs` reads only `RUFF_NO_CACHE`. The "cold" Python numbers of the older benchmark were therefore not cold, and the performance page and the lint guide say that nothing is reused. The wide benchmark gives every cold run an empty user cache folder instead.
- `RUFF_NO_CACHE=1` makes `rasp lint` and `rasp fmt` stop with "invalid value '1' for '--no-cache'", because the flag takes only `true` or `false`.
- SwiftLint keeps its own cache in `/var/tmp/SwiftLint` on Linux, also when rasp starts it with `RASP_NO_CACHE=1`. RuboCop keeps one in the user cache folder. Cold runs remove both, so measuring a Swift repository empties the SwiftLint cache of the machine.
- On facebook/react, `rasp fmt --check` refuses 1,206 of the 4,911 files of the prettier list, because they hold Flow syntax. Prettier itself stops there, because the plugin that its config names is not installed.
- `rasp lint` on a file outside `included` of `.swiftlint.yml` says "Linted" and "no problems", although it did not read the file. SwiftLint reports 18 problems for the same files of kean/Nuke when they are named. `eval/wide.py` therefore takes the file list from SwiftLint.

## Not covered

- One changed file with a warm cache. Warm runs are of an unchanged tree.
- Memory.
- clippy, go vet, buf and swift-format. The first two would build the measured repositories, buf takes one input per run and not a list of files, and swift-format ships only with a Swift toolchain.
