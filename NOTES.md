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

## Next

1. The two cheap steps above, with tests.
2. Run the independent parts of a first run beside each other.
