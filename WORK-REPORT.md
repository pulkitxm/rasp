# JR4: join train-75 and reviewed-74 into reviewed-75

State: work in progress on `wip-reviewed-75`.

## Done

- `origin/reviewed-74` (421eadd10) is the base. Merged: `train-75` (cf042c9e0) and `open-pr-proof` (fb90fc22d). Taken as commits: the 23 commits of `review-75-fixes` after train-75, `36be218fd` of `review-67-fixes`, `b1d71a4f4` of `review-68-fixes`, and the change of `wip-reviewed-74` to `src/deadcode/js/named_files.rs` with its test.
- `wip-joined` (a73c0d4a7) had joined the same batches. Its repairs of the tests that used a replaced program are taken.
- All tests of all sides are there by name; the exceptions are tests of code that is gone (the mirror folder and the start of shfmt).
- Compiles with all targets.

## Open

1. clippy on the last state, then the tests of the files with conflicts, then the whole suite with the parity tools.
2. fuzz_fmt with 400 cases, bench count against main, the site, hostile-run.py, the tests as a user that is not root, the build without optional languages.
