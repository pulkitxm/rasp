# Two repairs that #1095 cannot be merged without

Both were tried again with the released 0.1.10 and with the program of 0.1.11 (0b1a0b578). Both versions have them, and the release notes of 0.1.11 name them as known. 0.2.0 must not have them any more. Do these two first, before the smaller findings, and push each as its own commit with its test.

1. `rasp run --config FILE` and `rasp ci --config FILE`: every built-in step has to use the named file. Case: a.js holds `debugger;`, team.toml holds `[rules]` with `debug-leftovers = "error"`. `rasp check --config team.toml` ends with 1, `rasp run --config team.toml check` ends with 0 and must end with 1, also on the second run from the cache. Look at all steps: check, spell, env, schema, fmt, lint with and without args, audit.
   SQL: I could not repeat the crash in 0.1.10 or 0.1.11. `rasp lint --config team.toml` without a `[sql] dialect` checks a .sql file correctly there (exit 0 for a clean file, and the same findings as without the flag for a bad one). Your report calls it old. Please try it again with the released 0.1.10 and with the base, and correct the report. If the base has it, it is new there and has to be repaired together with this point.
2. `--affected`: a project with packages lib and app, where app needs lib with `workspace:*`. Delete packages/lib, `rasp run test --affected`: 0 tasks today, app must run. The same on a branch with `--affected=main` after the deletion is committed, the same for a deleted folder behind `link:../../ext/lib`, and for app/src as a symbolic link to a changed folder.
   If a full repair gets too large for tomorrow, the safe small version is enough: it has two parts, and both are needed:
   - When a package or a linked folder was deleted, run everything.
   - A package that reaches a changed folder or file through a symbolic link counts as affected. When that cannot be told for sure, run everything. I repeated this case in 0.1.10 and 0.1.11: packages/app/src links to ../../shared, shared/a.js changes, `rasp run test --affected` runs 0 tasks.
   Each case needs one test, and one test that an unrelated package still does not run.

Write under "Repaired" in WORK-REPORT.md: the commit, the test, and that the test fails without the repair.
