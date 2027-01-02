# Work report: two repairs of the base (CNA10, rows-finished-a-10)

Base: origin/settings-with-all-reviews (8274f3c7). Two commits. They belong to neither `js-rules-check-5-done` nor `editors-battle-5-done`; I found them while I tested those two.

## What was wrong and what changed

1. Clippy stopped on Windows: `has_told_that_it_waits` in `src/skipped.rs` is called on Unix only, and was built everywhere ("function is never used"). It is built on Unix alone now.
2. `tests/config_migrate.rs` stops a rasp with SIGINT, but did not hear signals itself. Started in the background of a shell, the test would wait for ever, and `every_test_program_that_sends_a_signal_can_do_so_in_the_background` failed on the base. It hears signals now, as the other test programs do.

## What is proven

- `python3 scripts/clippy-elsewhere.py` for Windows and macOS: one error less than on the base, and no finding left in `src/skipped.rs`.
- `signals_heard`: failed on the base, 2 of 2 pass now. `a_move_that_is_stopped_before_its_proof_is_undone` passes.
- `cargo fmt --all --check` is clean. I ran no whole test suite for this branch: no code of rasp changes on Linux or macOS, and the suite ran on the two other branches with the same base.

## Still open in the base, repaired by others

- Six places that clippy reports (`src/fmt/biome/kept.rs`, `src/workspaces/far/manifests.rs`, `tests/pipeline_far.rs`): `wip-rows-finished-c-8`, `wip-links-and-php-repaired-9`.
- `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` expects column 13 instead of 14: `wip-open-points-of-the-review-8`.

## For the release notes

Nothing. Users see no difference.

READY 97073df6b040a9133f9156f3db18742388ea2b0c
