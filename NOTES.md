# Python speed

Repeated runs already beat ruff. These notes are about first runs, measured on Linux with four
cores.

## What a first run spends beyond ruff

- `may_list_ignored` searched the text of `pyproject.toml` for the word `extend`. A project
  with `extend = true` in a table of another tool paid a second complete ruff walk.
- `engine_args` built the oxlint command line parser up to three times for each flag.
- Nested ruff configs are resolved once by rasp and once more by ruff.
- The survey walk, the ruff walk and the format walk run one after the other.
- `rasp fmt` scans each Python file for its nesting depth before it formats it.
- musl's `memcpy` for x86_64 starts a string instruction for every copy. In `rasp fmt` most
  copies are one to eight bytes long. In `perf record` of eight format runs of the ruff engine
  alone, built for musl, 12.7% of the samples were in `memcpy`, against 2% in the glibc build of
  ruff. With one thread on scrapy that engine took 1.25 times as long as ruff to format.

## Done

- No second walk for an `extend` key of another tool, one oxlint command line parser per flag.
- Largest file first, warnings in the order of the files. The warnings of a file are held until
  every file before it is checked.
- Own file search that reads the root config once and uses one thread below 1000 files.
- The record of a run is prepared beside the output and written after it, `rasp fmt --check`
  chooses other files beside the Python check.

## Measured

First runs with an empty cache in ms, release build with fat LTO for musl, ruff 0.17.7, hyperfine,
median of 5, 4 cores. Each folder holds the Python files, notebooks and configs of the project.

| project    | lint main | lint now |  ruff | fmt main | fmt now |   ruff |
| ---------- | --------: | -------: | ----: | -------: | ------: | -----: |
| aiohttp    |     102.1 |     85.9 |  90.3 |     98.7 |    99.2 |   70.8 |
| attrs      |      34.4 |     32.1 |  26.7 |     28.3 |    23.4 |   19.3 |
| black      |     284.7 |    186.9 | 602.5 |    428.9 |   334.8 |  258.6 |
| celery     |     100.5 |     97.0 | 125.7 |    415.1 |   405.3 |  298.0 |
| click      |      39.8 |     27.5 |  21.6 |     39.4 |    33.2 |   22.4 |
| django     |     342.5 |    331.9 | 371.0 |    319.4 |   339.0 |  242.2 |
| fastapi    |      82.0 |     90.9 |  69.4 |    116.2 |    98.3 |   57.6 |
| flask      |      34.5 |     29.6 |  21.6 |     35.4 |    33.2 |   21.5 |
| httpx      |      25.7 |     21.8 |  18.1 |     31.8 |    26.0 |   18.9 |
| pandas     |     424.6 |    350.8 | 317.9 |    391.2 |   375.7 |  295.8 |
| poetry     |      73.4 |     72.4 |  52.8 |     79.4 |    78.3 |   48.8 |
| pydantic   |     134.6 |    114.2 |  72.7 |    136.5 |   112.2 |   71.6 |
| pytest     |      77.9 |     74.9 |  63.5 |     83.7 |    87.2 |   52.3 |
| requests   |      23.0 |     18.4 |  17.0 |     29.7 |    24.9 |   19.8 |
| rich       |      42.1 |     35.6 |  38.2 |     43.9 |    45.1 |   27.6 |
| scrapy     |      95.0 |     89.7 |  85.0 |     78.2 |    81.4 |   54.2 |
| sqlalchemy |     349.2 |    321.2 | 648.1 |    645.6 |   678.6 |  499.0 |
| starlette  |      26.7 |     21.9 |  18.0 |     31.2 |    30.0 |   20.0 |
| sympy      |     321.0 |    298.2 | 253.8 |   2821.4 |  2777.8 | 2203.6 |
| typer      |      50.7 |     48.6 |  35.3 |     49.3 |    45.7 |   30.3 |

The geometric mean of `rasp` to ruff went from 1.18 to 1.03 for `lint` and from 1.54 to 1.44 for
`fmt --check`. Repeated runs take 0.21 and 0.37 times as long as ruff. One of 40 is slower than
ruff: `fmt --check` on black, which is never remembered because of a notebook that is no JSON.

## Known

- When rasp is killed or aborts, warnings about files behind an unfinished file are lost.
- `lint` says no warning about a config when the root config has `respect-gitignore = false` or an
  `extend` key: the walk that asks ruff for ignored files reads it first and says nothing.
- A faster version of the depth scan with a table of words brought nothing: 0.3 GB/s for both.

## Next

- Resolving the ruff config and searching for Python files beside the survey was built and
  dropped. It saved 1.4 to 9.5 ms of 38 to 163 ms on attrs, flask and scrapy. Ruff says each
  warning about a config once per process, whichever config is read first, so an early search
  changed the warnings of projects with nested configs, and changed them from run to run. It
  needs a fixed rule first for which config warnings `rasp` prints.
- `rasp` reads nested ruff configs once before the run without saying their warnings. A
  deprecated setting in a nested config is therefore not reported, while ruff reports it.
- Faster memory functions for the musl build. A pure Rust crate (`radixox-mem` 0.7.0) brought the
  engine from 1.25 to 0.92 times the time of ruff, but it is days old and hardly used. It is not
  part of this branch.
