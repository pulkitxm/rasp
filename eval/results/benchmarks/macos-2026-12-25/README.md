# Benchmark on macOS, 2026-12-25

`eval/run.py bench` on the same 19 pinned public repos as the sweep of 2026-12-24, one at a time on an Apple M4 Pro (14 cores, 24 GB). rasp 0.1.6 was built from main with the release profile, thin LTO and 16 codegen units, and ran with 4 threads; every repo started only while the Mac's 5-minute load was under 12. Times are hyperfine medians of warm runs.

Speed is the other tool's median divided by rasp's: above 1 means rasp is faster. Only commands that do the same job are compared.

| rasp command | compared with | repos | geometric mean | lowest | highest |
| --- | --- | ---: | ---: | ---: | ---: |
| `rasp grep` (grep) | rg | 19 | 0.94x | 0.75x | 1.40x |
| `rasp files` (files) | fd | 19 | 0.90x | 0.65x | 1.09x |
| `rasp loc` (loc) | tokei | 19 | 0.93x | 0.42x | 3.19x |
| `rasp spell` (spell) | typos | 19 | 0.97x | 0.44x | 4.84x |
| `rasp fmt` (fmt-prettier) | prettier | 8 | 25.89x | 10.04x | 131.86x |
| `rasp fmt` (fmt-biome) | biome | 9 | 3.63x | 1.70x | 10.96x |
| `rasp lint` (lint-eslint) | eslint | 10 | 19.30x | 9.04x | 51.47x |
| `rasp lint` (lint-oxlint) | oxlint | 10 | 2.60x | 0.63x | 4.87x |
| `rasp fmt` (fmt-python) | ruff format | 4 | 0.68x | 0.58x | 0.86x |
| `rasp lint` (lint-python) | ruff check | 4 | 0.86x | 0.80x | 0.94x |

Peak memory (maximum resident set size) is in each repo's file as `rss_mb`.

What this run shows:

- Formatting JavaScript and TypeScript, rasp is about 26 times as fast as prettier and 3.6 times as fast as biome; linting, about 19 times as fast as eslint and 2.6 times as fast as oxlint.
- `rasp grep`, `rasp files` and `rasp loc` lose by 1 to 10 ms to rg, fd and tokei on small repos. rasp starts in 3.5 ms where they start in 1.7 to 2.5 ms (`startup_s` in environment.json), and that difference is most of the gap.
- ruff is faster than rasp on all 4 Python repos here: 1.2 to 1.7 times when formatting and 1.1 to 1.25 times when linting.
- `rasp fmt` exited 2 on firebase/flutterfire, mattermost/mattermost-mobile and meta/zstd because some files could not be formatted (a Data Connect .gql file, shell scripts with bash features, and the two zstd files the sweep describes). Its first run on meta/zstd took 387 s while the Mac was busy; that is being reproduced on a clean machine.
- Full-project `rasp lint` runs every linter the project needs (clang-tidy, dart analysis, ruff and more), so it is not compared with a single tool here.
