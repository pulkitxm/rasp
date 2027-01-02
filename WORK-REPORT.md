# Windows, Ctrl-Z, cache keys and the page audit

Work in progress, not finished. The commits below this file are in their final
order, but the whole set of tests has not run on them yet.

- Windows: 9 commits; clippy for Windows is clean, tests inside rasp-cli have not run.
- Ctrl-Z, Ctrl-C and a closed terminal: done, `tests/stopped_runs.rs`, 0 of 8 before, 8 of 8 after.
- Keys of cached tasks: done, `tests/pipeline_key.rs`, more than 50 wrong "cached" before, none after.
- `rasp audit web --fix`: still in work.
