# Benchmark notes

`eval/wide.py` times every rasp command on the pinned public repositories of `eval/repos.toml`, on the whole repository, one package and one file, with a cold and a warm cache, next to the tool it replaces. [The benchmarks page](https://rasp.pulkit.page/benchmarks/) shows the results.

## Results

linux-x64-vm: rasp 0.1.6 at `6df2f6a4b`, 293 repositories in 19 languages, 282,090 timed runs behind 28,209 medians, measured 2026-12-24 to 2026-12-25 on Intel(R) Xeon(R) Processor @ 2.60GHz, Intel(R) Xeon(R) Processor @ 2.30GHz, Intel(R) Xeon(R) Processor @ 2.10GHz. `python3 eval/wide.py report --markdown wide.md` writes every row, these included.

Whole repository, rasp alone:

| Command         | Repos | Cold median | Warm median | Slowest cold |
| --------------- | ----- | ----------- | ----------- | ------------ |
| check           | 293   | 26 ms       | 16 ms       | 649 ms       |
| deadcode        | 291   | 38 ms       | n/a         | 4.11 s       |
| deadcode-js     | 91    | 119 ms      | n/a         | 3.69 s       |
| deadcode-python | 117   | 37 ms       | n/a         | 1.60 s       |
| doctor          | 284   | 272 ms      | n/a         | 8.04 s       |
| files           | 293   | 14 ms       | n/a         | 280 ms       |
| fmt             | 214   | 217 ms      | 95 ms       | 9.00 s       |
| grep            | 293   | 15 ms       | n/a         | 397 ms       |
| lint            | 201   | 591 ms      | 124 ms      | 8.51 s       |
| loc             | 293   | 26 ms       | n/a         | 533 ms       |
| spell           | 289   | 213 ms      | 48 ms       | 6.53 s       |
| startup         | 293   | 1.7 ms      | n/a         | 12 ms        |

Slower than the tool it replaces: the median speedup, then the number of repositories. Rows with few repositories say little.

| Case                                | Cache | Whole repository | One package | One file    |
| ----------------------------------- | ----- | ---------------- | ----------- | ----------- |
| fmt-php against mago                | cold  | 0.06x (23)       | 0.11x (6)   | 0.33x (25)  |
| fmt-shell against shfmt             | cold  | 0.21x (170)      | 0.27x (9)   | 0.25x (187) |
| fmt-c against clang-format          | cold  | 0.58x (84)       | 0.42x (9)   | 0.33x (97)  |
| fmt-java against google-java-format | cold  | 0.46x (48)       | 0.41x (20)  | 0.34x (51)  |
| lint-php against mago               | warm  | 0.42x (26)       | 0.55x (6)   | 0.53x (26)  |
| lint-php against mago               | cold  | 0.42x (26)       | 0.55x (6)   | 0.52x (26)  |
| lint-oxlint against oxlint          | cold  | 0.48x (181)      | 0.44x (37)  | 0.43x (181) |
| lint-oxlint against oxlint          | warm  | 0.48x (181)      | 0.45x (37)  | 0.44x (181) |
| fmt-kotlin against ktlint           | cold  | 0.47x (5)        | 0.48x (3)   | 0.48x (47)  |
| fmt-ruby against rubocop            | cold  | 0.48x (11)       | n/a         | 0.48x (28)  |
| fmt-dart against dart               | cold  | 0.51x (20)       | 0.49x (5)   | 0.74x (20)  |
| fmt-terraform against terraform     | cold  | 0.50x (2)        | n/a         | 0.82x (3)   |
| fmt-shell against shfmt             | warm  | 0.62x (170)      | 0.54x (9)   | 0.53x (187) |
| lint-actions against actionlint     | cold  | 0.75x (257)      | n/a         | 0.57x (263) |
| fmt-go against gofmt                | warm  | 3.59x (30)       | 0.87x (3)   | 0.58x (31)  |
| fmt-go against gofmt                | cold  | 3.60x (30)       | 0.88x (3)   | 0.58x (31)  |
| fmt-rust against rustfmt            | cold  | 0.60x (38)       | 0.59x (18)  | 0.61x (40)  |
| fmt-ruff against ruff               | cold  | 0.64x (110)      | 0.62x (3)   | 0.60x (116) |
| fmt-ruff against ruff               | warm  | 0.66x (110)      | 0.66x (3)   | 0.63x (116) |
| lint-docker against hadolint        | cold  | 0.84x (94)       | 0.65x (2)   | 0.80x (95)  |
| lint-shell against shellcheck       | cold  | 0.87x (166)      | 0.67x (9)   | 0.66x (197) |
| lint-swift against swiftlint        | cold  | 0.75x (48)       | 0.87x (1)   | 0.68x (50)  |
| lint-ruff against ruff              | cold  | 0.79x (117)      | 0.75x (4)   | 0.75x (117) |
| lint-swift against swiftlint        | warm  | 0.76x (48)       | 0.90x (1)   | 0.85x (50)  |
| spell against typos                 | cold  | 1.04x (253)      | 0.83x (120) | 0.77x (293) |
| spell against typos                 | warm  | 4.27x (254)      | 0.89x (120) | 0.78x (293) |
| files against fd                    | none  | 0.81x (293)      | n/a         | n/a         |
| lint-ruff against ruff              | warm  | 0.85x (117)      | 0.83x (4)   | 0.81x (117) |
| lint-sql against sqruff             | warm  | 1.15x (44)       | 0.86x (2)   | 0.84x (44)  |
| lint-sql against sqruff             | cold  | 1.15x (44)       | 0.88x (2)   | 0.84x (44)  |
| loc against tokei                   | none  | 1.48x (293)      | 0.85x (120) | 0.99x (293) |
| lint-ruby against rubocop           | warm  | 0.91x (13)       | n/a         | 0.95x (28)  |
| grep against rg                     | none  | 0.97x (293)      | 0.96x (120) | 0.93x (293) |
| lint-ruby against rubocop           | cold  | 0.96x (13)       | n/a         | 0.97x (28)  |
| lint-kotlin against ktlint          | cold  | 0.97x (13)       | 0.97x (4)   | 0.97x (50)  |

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
