# Python speed, round 3

## Decisions

- This round starts from main. The earlier rounds are on main already.
- Repeated runs already beat ruff, so this round is only about first runs.
- Commits use the git identity the session came with. Nothing changed it.

## What a first run spends beyond ruff

- `may_list_ignored` searched the text of `pyproject.toml` for the word `extend`. A project
  with `extend = true` in a table of another tool paid a second complete ruff walk.
- `engine_args` built the oxlint command line parser up to three times for each flag.
- Nested ruff configs are resolved once by rasp and once more by ruff.
- The survey walk, the ruff walk and the format walk run one after the other.
- `rasp fmt` scans each Python file for its nesting depth before it formats it.

- musl's `memcpy` for x86_64 starts a string instruction for every copy. In `rasp fmt` most
  copies are one to eight bytes long, and 12.7% of the samples were in `memcpy`, against 2% in
  the glibc build of ruff. The ruff engine alone, built for musl with one thread on scrapy, took
  1.25 times as long as ruff to format.

## Done

- No second walk for an `extend` key of another tool, one oxlint command line parser.
- Largest file first, warnings in the order of the files.
- Own file search that reads the root config once and uses one thread on small projects.
- The record of a run is written beside the output, `rasp fmt --check` chooses other files
  beside the Python check.

## Next

- Resolve the root config and search for Python files beside the survey.
- Faster memory functions for the musl build. A pure Rust crate (`radixox-mem` 0.7.0) brought the
  engine from 1.25 to 0.92 times the time of ruff, but it is days old and hardly used. It is not
  part of this branch.
