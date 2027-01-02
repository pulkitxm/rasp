# Work report: rows-finished-c (C8)

Base: settings-with-all-reviews (8274f3c7). The task was to finish two branches. Each has its own WORK-REPORT.md:

- agents-use-rasp-5-done: skills, MCP server, rules for coding agents, and what 40 projects showed about the other commands.
- audit-web-battle-5-done: rasp audit web against Lighthouse, and its --fix.

This branch holds only what belongs to neither: two repairs of the base.

## What was wrong and is repaired

1. `cargo clippy --all-targets -- -D warnings` stopped on the base with five errors in the program and one in a test. No behaviour changes. Both other branches start with the same commit, so a merge has it once.
2. `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` in tests/html_and_json_rules.rs failed on the base: it expected column 13, where the number stands, but `css-unknown-unit` names the unit at 14, as the test above it expects. Other branches have the same repair (4550e2d3).

## Checks

- Clippy is clean on a merge of both branches, which contain commit 1.
- tests/html_and_json_rules.rs: 30 of 30 pass with commit 2.
- The whole suite, 12,852 tests, ran on that merge. Besides the test of point 2 one more test fails on the base: `every_test_program_that_sends_a_signal_can_do_so_in_the_background`, repaired on check-the-new-base as fafec1b7.

## Still open

- On Windows `has_told_that_it_waits` in src/skipped.rs is not used, which clippy refuses. check-the-new-base has the repair.
- More repairs, found in a second row, are on rows-finished-c-8-next, which stands on both finished branches.

## For the release notes

Nothing.

READY 94794e87b9d44d1e68365c44620e2f4b7fee46a6
