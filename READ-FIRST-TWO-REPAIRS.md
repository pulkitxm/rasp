# Two repairs that #1095 cannot be merged without

Both were tried again with the released 0.1.10 and with the program of 0.1.11 (0b1a0b578). Both versions have them, and the release notes of 0.1.11 name them as known. 0.2.0 must not have them any more. Do these two first, before the smaller findings, and push each as its own commit with its test.

1. `rasp run --config FILE` and `rasp ci --config FILE`: every built-in step has to use the named file. Case: a.js holds `debugger;`, team.toml holds `[rules]` with `debug-leftovers = "error"`. `rasp check --config team.toml` ends with 1, `rasp run --config team.toml check` ends with 0 and must end with 1, also on the second run from the cache. Look at all steps: check, spell, env, schema, fmt, lint with and without args, audit.
   The crash of `--config` with SQL files has to be repaired before or together with it, otherwise a project with .sql files that passes today turns red.
2. `--affected`: a project with packages lib and app, where app needs lib with `workspace:*`. Delete packages/lib, `rasp run test --affected`: 0 tasks today, app must run. The same on a branch with `--affected=main` after the deletion is committed, the same for a deleted folder behind `link:../../ext/lib`, and for app/src as a symbolic link to a changed folder.
   Each case needs one test, and one test that an unrelated package still does not run.

Write under "Repaired" in WORK-REPORT.md: the commit, the test, and that the test fails without the repair.
