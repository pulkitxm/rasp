# JR4: join train-75 and reviewed-74 into reviewed-75

State: work in progress on `wip-reviewed-75`.

## Done

- `origin/reviewed-74` (421eadd10) is the base, `origin/train-75` (cf042c9e0) is merged into it. All conflicts are resolved by hand.
- Both sides replaced programs. After the merge `rasp fmt` downloads nothing and starts at most an installed RuboCop. Programs that are still downloaded are linters: shellcheck, mago, lychee, clang-tidy, Checkstyle and PMD.

## Open

1. Compile everything (`cargo check --workspace --all-targets --locked`), then clippy.
2. Tests and scripts that still use shfmt, google-java-format or ktlint as the example of a started or downloaded program: tests/fmt_stuck_file.rs, tests/child_killed_early.rs, tests/tool_failures.rs, tests/fmt_cache.rs, tests/tool_downloads.rs, tests/support/falsely_clean, tests/cache_honest/formatters.rs, tests/shared_format_runs.rs, tests/fmt_second_run.rs, tests/unprepared_system.rs, tests/lint_fix_counts.rs, tests/refused_threads.rs, tests/missing_tools.rs, scripts/hostile-run.py.
3. Take the newer commits of review-74-fixes, review-71-fixes, review-67-fixes, review-68-fixes, review-75-fixes, wip-review-75-fixes, wip-reviewed-74, wip-review-68-fixes, wip-review-67-fixes and train-74.
4. Compare the test names of both sides with the result.
5. The long checks: whole suite with the parity tools, fuzz_fmt with 400 cases, bench count, site build, tests as a user that is not root.
