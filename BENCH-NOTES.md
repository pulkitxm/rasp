# Benchmark notes

`eval/wide.py` times every rasp command on the pinned public repositories of `eval/repos.toml`, on the whole repository, one package and one file, with a cold and a warm cache, next to the tool it replaces. [The benchmarks page](https://rasp.pulkit.page/benchmarks/) shows the results.

## Results

linux-x64-vm: rasp 0.1.6 at `6df2f6a4b`, 80 repositories in 19 languages, 75,360 timed runs behind 7,536 medians, measured 2026-12-24 to 2026-12-24 on Intel(R) Xeon(R) Processor @ 2.60GHz, Intel(R) Xeon(R) Processor @ 2.30GHz. `python3 eval/wide.py report --markdown wide.md` writes every row, these included.

Whole repository, rasp alone:

| Command         | Repos | Cold median | Warm median | Slowest cold |
| --------------- | ----- | ----------- | ----------- | ------------ |
| check           | 80    | 23 ms       | 15 ms       | 649 ms       |
| deadcode        | 80    | 55 ms       | n/a         | 2.37 s       |
| deadcode-js     | 30    | 98 ms       | n/a         | 940 ms       |
| deadcode-python | 25    | 52 ms       | n/a         | 1.60 s       |
| doctor          | 79    | 284 ms      | n/a         | 8.04 s       |
| files           | 80    | 13 ms       | n/a         | 178 ms       |
| fmt             | 59    | 140 ms      | 79 ms       | 8.53 s       |
| grep            | 80    | 13 ms       | n/a         | 206 ms       |
| lint            | 59    | 405 ms      | 101 ms      | 7.92 s       |
| loc             | 80    | 24 ms       | n/a         | 346 ms       |
| spell           | 79    | 177 ms      | 40 ms       | 3.39 s       |
| startup         | 80    | 1.4 ms      | n/a         | 12 ms        |

Slower than the tool it replaces: the median speedup, then the number of repositories. Rows with few repositories say little.

| Case                                | Cache | Whole repository | One package | One file   |
| ----------------------------------- | ----- | ---------------- | ----------- | ---------- |
| fmt-php against mago                | cold  | 0.06x (4)        | 0.14x (3)   | 0.35x (6)  |
| fmt-shell against shfmt             | cold  | 0.21x (44)       | 0.31x (1)   | 0.26x (52) |
| lint-sql against sqruff             | cold  | 1.19x (12)       | 0.25x (1)   | 0.90x (12) |
| lint-sql against sqruff             | warm  | 1.18x (12)       | 0.25x (1)   | 0.88x (12) |
| lint-php against mago               | warm  | 0.30x (6)        | 0.48x (3)   | 0.53x (6)  |
| lint-php against mago               | cold  | 0.30x (6)        | 0.48x (3)   | 0.53x (6)  |
| fmt-java against google-java-format | cold  | 0.49x (12)       | 0.41x (6)   | 0.36x (14) |
| fmt-c against clang-format          | cold  | 0.78x (18)       | 0.40x (1)   | 0.37x (20) |
| lint-oxlint against oxlint          | cold  | 0.47x (50)       | 0.44x (12)  | 0.41x (50) |
| lint-oxlint against oxlint          | warm  | 0.46x (50)       | 0.44x (12)  | 0.41x (50) |
| fmt-ruby against rubocop            | cold  | 0.48x (3)        | n/a         | 0.48x (7)  |
| fmt-dart against dart               | cold  | 0.48x (4)        | 0.81x (3)   | 0.62x (4)  |
| fmt-kotlin against ktlint           | cold  | n/a              | n/a         | 0.49x (12) |
| fmt-shell against shfmt             | warm  | 0.60x (44)       | 0.53x (1)   | 0.56x (52) |
| fmt-rust against rustfmt            | cold  | 0.53x (11)       | 0.61x (4)   | 0.61x (12) |
| lint-shell against shellcheck       | cold  | 0.87x (47)       | 0.54x (1)   | 0.65x (53) |
| lint-actions against actionlint     | cold  | 0.75x (71)       | n/a         | 0.55x (74) |
| fmt-go against gofmt                | cold  | 3.67x (6)        | n/a         | 0.57x (7)  |
| fmt-go against gofmt                | warm  | 3.69x (6)        | n/a         | 0.58x (7)  |
| fmt-ruff against ruff               | cold  | 0.64x (23)       | n/a         | 0.58x (25) |
| fmt-ruff against ruff               | warm  | 0.65x (23)       | n/a         | 0.60x (25) |
| lint-swift against swiftlint        | cold  | 0.72x (15)       | n/a         | 0.68x (15) |
| lint-ruff against ruff              | cold  | 0.78x (25)       | n/a         | 0.75x (25) |
| lint-swift against swiftlint        | warm  | 0.78x (15)       | n/a         | 0.86x (15) |
| spell against typos                 | cold  | 1.02x (70)       | 0.84x (38)  | 0.79x (80) |
| spell against typos                 | warm  | 4.04x (70)       | 0.89x (38)  | 0.79x (80) |
| lint-ruff against ruff              | warm  | 0.84x (25)       | n/a         | 0.81x (25) |
| files against fd                    | none  | 0.82x (80)       | n/a         | n/a        |
| fmt-terraform against terraform     | cold  | n/a              | n/a         | 0.83x (1)  |
| lint-docker against hadolint        | cold  | 0.83x (28)       | n/a         | 0.83x (28) |
| loc against tokei                   | none  | 1.35x (80)       | 0.86x (38)  | 1.02x (80) |
| lint-ruby against rubocop           | warm  | 0.90x (5)        | n/a         | 0.96x (7)  |
| lint-kotlin against ktlint          | cold  | 0.92x (4)        | 0.96x (1)   | 0.97x (13) |
| lint-ruby against rubocop           | cold  | 1.09x (5)        | n/a         | 0.97x (7)  |
| grep against rg                     | none  | 0.98x (80)       | 0.98x (38)  | 0.98x (80) |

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
