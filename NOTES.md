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
- The scan of `rasp lint` asks the file system once about each file, and once more for a link, not
  up to three times. It does not trust the walk for it, although that is faster still: a file that
  turned into a FIFO since then would make a linter hang. With nested ruff configs, folders are
  checked for vendored names only where such a config lies, and above Python files when a config
  cannot be read.
- The set of checked files must compare paths and not bytes: `./sub//a.py` and `sub/a.py` are one
  file.
- Nested ruff configs are read one after the other on the main thread. Reading them with rayon
  starts its global pool before oxlint can give it the size of `--threads`.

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
