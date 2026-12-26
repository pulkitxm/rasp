# SWF: files that change twice and results that differ

The weekly sweep over 1195 projects named 34 projects as "non-idempotent" and 10 as "nondeterministic". Every row was looked at. Seven causes were found and six of them are fixed, one commit each, each with a test that fails without the fix. The cause of an eighth case (rrousselGit/riverpod) is only inferred, and nothing was changed for it.

## The 34 non-idempotent rows

Each project was run with a build of this branch in the release profile and target of the sweep (musl, fat LTO): `rasp fmt .`, `rasp fmt .`, `rasp fmt --check .`, one cache folder for the three, trees compared after each run. That build had commits 1 to 5 on the first base (see "Checks").

- In 33 of the 34 projects the second run changes no file. The row comes from the exit code: `eval/sweep.py` sets `idempotent` to false when `fmt --check` ends with 1, whatever the first two runs said, and in these projects all three commands end with 1, because rasp found files that it must not change.
- **Fault, fixed:** in 5 of them (zml/zml, HandBrake/HandBrake, pester/Pester, pydantic/pydantic, pypa/pip) those files are lockfiles: `packages.lock.json`, `pylock.toml`, `pylock.*.toml`. The guide says that a lockfile is passed over and never fails a run, and `package-lock.json` or `Cargo.lock` are, but a lockfile that rasp knew only from its second list made every `rasp fmt` exit 1 for good. Now each lockfile is passed over by its name. All 5 projects end with 0, 0, 0, also with a release build (without LTO) of the last commit.
- **No fault of rasp, left as it is:** in 28 projects the files are database migrations, recorded test output, encrypted files or files listed in a checksum file. `rasp fmt` does not write them and every mode ends with 1. The guide says so ("Every mode exits 1"), and `tests/kept_files.rs` and `tests/left_files_fail.rs` hold it. The kind was read for each project and fits its files.
- **slopus/happy** is the only project where the second run changed a file, see "What is left".

### For the session that owns eval/

The label is wrong for the 28 rows. `idempotence()` in `eval/sweep.py` should not call a project non-idempotent when the second run rewrote nothing and `fmt` itself had already ended with 1 with the note "not changed, because they are ...". eval/ was not touched here.

## The 10 nondeterministic rows

| project                                                                                  | cause                                                                                                                                                                                                                                                              | fix                                                                |
| ---------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------ |
| mudler/LocalAI                                                                           | gcc prints a quoted source line as `   12 \|   code`, but a line number of six digits has no blank in front. rasp took that line for a problem of `go vet`. On the next run the package came from Go's cache, the warning was not printed and the result differed. | a quoted line is known by its number and bar                       |
| firecrawl/firecrawl, microsoft/rnx-kit                                                   | an oxlint config that does not load is told with what Node printed, and Node starts its warnings with its process number                                                                                                                                           | Node prints no warnings there                                      |
| Sjj1024/PakePlus, farion1231/cc-switch, unionlabs/union, openinterpreter/openinterpreter | several crates do not build. With `--keep-going` cargo always tries all of them but ends them in any order, and rasp named the first                                                                                                                               | the failures are sorted before one is named                        |
| bazel-contrib/rules_foreign_cc                                                           | a `#pragma message` with `__TIME__`, which clang-tidy reports                                                                                                                                                                                                      | clang-tidy runs with `SOURCE_DATE_EPOCH=0`, unless the user set it |
| open-ani/animeko                                                                         | ktlint fails inside a rule for 239 files. When the JVM has compiled the failing code, HotSpot throws an exception without a message to save time, so the reason was told in one run and not in the next                                                            | ktlint runs with `-XX:-OmitStackTraceInFastThrow`                  |
| rrousselGit/riverpod                                                                     | the analyzer plugins of the project, inside `dart analyze`, see "What is left"                                                                                                                                                                                     | none                                                               |

### Runs

Equal runs of `rasp lint --output-format json` (animeko: `rasp fmt --check --output-format json .`) with a new cache folder each, compared byte for byte without the duration. "Busy" means six endless loops on 4 cores, most of the time next to compilers.

| project                         | idle                                                   | busy                                                 |
| ------------------------------- | ------------------------------------------------------ | ---------------------------------------------------- |
| bazel-contrib/rules_foreign_cc  | 10 runs, 1 result                                      | 10 runs, 1 result                                    |
| microsoft/rnx-kit               | 10 runs, 1 result                                      | 10 runs, 1 result                                    |
| firecrawl/firecrawl             | 10 runs, 1 result                                      | 10 runs, 1 result                                    |
| Sjj1024/PakePlus                | 10 runs, 1 result (rasp 0.1.6: 8 runs, 3 results)      | 10 runs, 1 result                                    |
| farion1231/cc-switch            | 10 runs, 1 result                                      | 10 runs, 1 result                                    |
| openinterpreter/openinterpreter | 10 runs, 1 result                                      | 10 runs, 1 result                                    |
| rrousselGit/riverpod            | 10 runs, 1 result                                      | 10 runs, 1 result                                    |
| mudler/LocalAI                  | 6 runs, 1 result, the first two with an empty Go cache | 10 runs next to the test suite and a build, 1 result |
| open-ani/animeko                | not run on idle cores                                  | 3 runs next to other work, 1 result (40 minutes)     |
| unionlabs/union                 | not run                                                | not run                                              |

- unionlabs/union could not be repeated: its workspace takes crates from git.sr.ht, which this container may not reach. Its row in the sweep log has the same form as PakePlus (another crate named), and the test for two dependencies with an error is made after it.
- animeko was not run 10 times, because one run takes 13 minutes. The cause was shown with ktlint itself: with the JVM made to compile early, 222 of 239 failures lost their message, and with the new flag none did.
- openinterpreter and cc-switch were not run with the version before the fix.

## Commits

1. Take a C compiler's quoted line with a long number for what it is
2. Tell why an oxlint config does not load without a process number
3. Name the same broken crate whichever one cargo ends first
4. Give clang-tidy a fixed clock (with one sentence in the lint guide)
5. Pass over every lockfile when formatting
6. Keep Java from leaving out why a ktlint rule failed

## Checks

Base: the branch of #982 at first, then `origin/main` at 0f781581 (#1007), on which everything in this list was run again unless it says otherwise.

- `cargo fmt --all --check`: clean.
- `cargo clippy --locked --all-targets -- -D warnings`: clean.
- Windows and macOS: `cargo check --all-targets --target x86_64-pc-windows-msvc` stops in the build script of `psm`, which needs Microsoft's C compiler. `scripts/clippy-elsewhere.py`, which CI uses for this and which stands in for that compiler, runs clippy over all targets for Windows and macOS: clean.
- `cargo test --workspace --no-fail-fast` with the tools of `.github/actions/parity-tools`: 8933 tests passed, 1 failed (`the_installed_programs_name_the_same_options`, see below; it passes with a `dnf` that starts).
- Each new test fails without its fix, shown on the first base: the source was set back to the base with the new tests kept, and all 8 failed.
- Each new test ran 30 times with six endless loops on 4 cores: no failure, on the first base and again on the last commit.
- As a user that is not root, on the first base: honest_files (26), audit_fix (198), ci_import (96), ci_linters (19), clang_tidy_sources (18), daemon (31), fmt_unchecked (23), hard_links (30), hostile_trees (4), java_closed_files (4), ruby_built_in (50), scoped_files (5), sql_dialects (165), sql_safety (77), unsaved_fixes (3), left_files_fail (52), ktlint_internal_error (2), lint_names_the_same_crate (3), oxlint_js_config (10): all pass. On the last commit again: honest_files, left_files_fail, lint_names_the_same_crate, clang_tidy_sources, ktlint_internal_error, oxlint_js_config: all pass.
- `scripts/bench.py count --limit 3`, built as in the job "No command gets slower", against 0f781581: the most is `fmt warm` with +1.1%, then `python fmt warm` with +0.9%. All others are within 0.1%.
- The projects of the nondeterministic rows ran with an optimised build without LTO, on the first base.

## Every test that failed, and why

- 12 tests of `java_lint_cache` with the first form of the ktlint fix, which gave the new flag to every Java tool. The stand-in for `java` in that test skips each file when `:-` is anywhere in its arguments. The flag now goes to ktlint alone, where the fault was shown.
- `bench.py count` with the first form of the lockfile fix: `python fmt warm` needed 3.0% more. The check now passes over names with a common code extension at once, as `keep.rs` does elsewhere.
- `the_installed_programs_name_the_same_options` (rasp-ci): `dnf` of this container does not start, because it is built for another Python than `python3`. With a `dnf` that starts it passes.
- `cargo_ends_with_rasp_and_leaves_no_lockfile`: failed once because the suite was started under `nohup`, so SIGHUP was ignored. Without `nohup` it passes.
- 28 parity tests with knip and vulture, in a run that was stopped: the tools were not installed. With them they pass.
- As the user that is not root, at first: tests of ci_import, clang_tidy_sources, daemon and hard_links, because that user had no cargo, no certificates and no right to write to `target/tmp`. With these they pass.

## Decisions

- Exit code 1 for files that must not change stays, because the guide and tests ask for it.
- A lockfile that only the second list of rasp knows is passed over by `rasp fmt` alone. `rasp check` still reads it as before.
- `__TIME__` and `__DATE__` in findings of clang-tidy are now those of 1 January 1970. A user who sets `SOURCE_DATE_EPOCH` keeps that moment, and it is part of the cache key.

## What is left

- **slopus/happy**, `ConversationTest.kt` (171 KB, 2846 lines). One run of ktlint on this file took between 79 and more than 112 s of processor time here, and the limit is 120 s for a file. On the runner of the sweep the first run went past it and the next did not. This is told by the numbers and the missing rewrite, not by a log of that run. rasp does not hide it: with a lower limit (15 s) both runs leave the file alone, name it, say `java used more than 15s of processor time; raise [limits] in rasp.toml` and end with 2. 97% of the samples of a profile are in ktlint's search for suppressions, which reads the whole file again after each correction. The full compiler of the JVM, which rasp uses for long runs, is not faster (90 s against 79 s alone, 112 s against more than 112 s side by side). The limit was not raised, as the rules say. It needs a change in ktlint.
- **rrousselGit/riverpod**. The project turns on two analyzer plugins of its own, and `dart analyze` runs them. The sweep's first run had 59587 errors, which is exactly what every run here has. The second had 16 fewer. The lost findings that the sweep names are `rule_visitor`, a rule that only the plugin has, and the plugins bring 27 findings in all. So `dart analyze` most likely ended before the plugins had sent everything. This could not be repeated: 20 runs of rasp, 3 runs of `dart analyze` with an empty home (the plugins are built again) and 6 runs on one core gave the same findings. rasp cannot see from the output that something is missing, so nothing was changed.
- The label "non-idempotent" in eval/, see above.

FIX READY a488c788baec6c989235e13d608cf8bece8bab8c
