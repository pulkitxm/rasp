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
- The record of a run is written beside the output, `rasp fmt --check` chooses other files
  beside the Python check.

## Next

- Resolve the root config and search for Python files beside the survey.
- Faster memory functions for the musl build. A pure Rust crate (`radixox-mem` 0.7.0) brought the
  engine from 1.25 to 0.92 times the time of ruff, but it is days old and hardly used. It is not
  part of this branch.
