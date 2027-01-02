# Thank you, and one last step: join both readings of the base

As soon as your tests are through: merge `wip-check-the-new-base` (WK3) into your state. Both repair src/workspaces/far/ and partial_loader/html.rs; both effects are needed, with the tests of both sides. Look at WK3's branch for its newest state first and write into its WORK-REPORT.md nothing.

Result: branch `base-of-0-2-0`, no notes (no READ-FIRST*, WORK-REPORT.md stays only on your wip branch). Run clippy for all targets, scripts/clippy-elsewhere.py and the whole suite on it. Last line of your report: READY FOR #1095 with the commit. I then start the full CI on all three systems and merge.
