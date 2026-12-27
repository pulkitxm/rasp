SAFE TO MERGE together with the repairs of this branch. NOT SAFE without them: the jobs "Format and lint" (clippy), "Spelling" and "rasp checks itself" fail on the batch alone, and the faults 1 to 13 and 16 to 18 stay in it.

# RV74: review of land-74

## Repairs on this branch, one commit each

Each has a test that fails without it, or is itself a check of the CI that failed (14, 15 and 19).

1. `src/deep_json.rs`: a `//` comment also ends at U+2028 and U+2029. Before, `//` and U+2028 in front of many brackets in biome.json hid them from the count of the depth, and the run ended with a stack overflow.
2. `src/env/mod.rs`: references of a .env file that multiply each other stop at 1 MiB for the whole file. Before, a file of 60 short lines filled the memory.
3. `src/env/dotenv.rs`: a value without quotes ends at its first ` #`, also after a tab. Before, `A=1<tab># one #two` was read as a longer value.
4. `src/i18n/splice.rs`: the comment behind a YAML value stays when the value is filled in. Before, it was deleted.
5. `src/i18n/write.rs`: only whole, valid tags are written raw into Android strings, and `&` in an address becomes `&amp;`. Before, the file could become invalid XML.
6. `src/schema/yaml.rs`: a YAML file without any text holds nothing to check, as on main. The batch reported `null` against the schema.
7. `src/migrate/mod.rs`: names and lines of the project reach the terminal with their control characters shown. Before, they were sent raw.
8. `src/pipeline/init.rs`: the branch in the workflow of `rasp init --ci github` is written so that YAML and the patterns of GitHub read exactly that branch. Before, a name with an unusual sign gave a workflow that does not parse, and `+` or a leading `!` meant something else.
9. `crates/rasp-oxc-formatter-css/src/format.rs`: an unclosed bracket is named at once, also when comments or texts hold closing brackets. Before, 401 times `/*)*/(` in SCSS never ended.
10. `src/i18n/extract.rs`, `src/i18n/mod.rs`: `rasp i18n extract --check` fails when a text is left for a person (exit 1) or a file was not read (exit 2), and no longer says "no hardcoded strings" then. The fault is on main too; the batch adds one more way into it, "nested too deeply". Texts below a namespace that is built at runtime now count as well, which main let pass.
11. `src/i18n/mod.rs`: texts, keys and paths of `rasp i18n` reach the terminal with their control characters shown.
12. `crates/rasp-write/src/room.rs`: a run that is killed between the creation of its folder in `.git/rasp-staged` and the lock in it left the folder behind for the next runs too. This is on main as well, and it made `tests/killed_runs.rs` fail once here.
13. `src/pipeline/mod.rs`, `src/hooks/run.rs`, `src/hooks/install.rs`, `src/loc/mod.rs`, `src/cli.rs`, `src/ruff_capture.rs`: names of tasks and hooks, findings inside `rasp run` and `rasp ci`, names of unknown options and paths of Python files in `rasp fmt --check` sent control characters raw. The batch promises in `tests/hostile_project.rs` that nothing of a project does; the test now covers these commands too. `rasp fmt --diff`, `rasp grep` and `rasp files` stay exact, as they are a patch or made for other programs.
14. `_typos.toml`: the Polish and German texts of the new `tests/i18n_written_files.rs` made the job "Spelling" fail with 14 errors. The file is on the list of such tests now.
15. `site/src/pages/docs/i18n.astro`: `rasp fmt --check` on rasp itself failed for this page (a union of two batches), so the job "rasp checks itself" would have failed.
16. `src/strict.rs`, `src/main.rs`, `src/cli.rs`, `src/deadcode/mod.rs`, `src/i18n`, `src/watch/report.rs`: names in the list of files that were not checked (`--strict`), in warnings and in failures of tools went to stderr raw. They are shown now; the colors of a tool stay. In `src/deadcode/mod.rs` the line is letter for letter the one of main (9266c924f).
17. `src/i18n/formats.rs`: the new rule of never-falsely-clean called valid lines of a PO file an error when a tab, several blanks or no blank stood between the keyword and its text (`msgid  "Bye"`). main left such lines out without a word. They are read now.
18. `src/cli.rs`, `src/strict.rs`, `src/fmt_output.rs`, `src/ruff_capture.rs`, `src/oxlint.rs`, `src/doctor/mod.rs`, `src/agents/mod.rs`, `src/env/mod.rs`, `src/hooks/migrate.rs`, `src/ci`, `src/tools/sql_config.rs`, `src/write.rs`: the same for the names of files without a linter, of files that a rule leaves out, for the line of GitHub about files that were not checked, and for the notes of these commands. Found because `rasp lint` with such a name printed it raw. The tests cover `lint`, `fmt --check`, `check` and `spell` with `--strict` and GitHub; the notes of `hooks migrate`, `ci`, `doctor`, `agents` and `env` got the same call without a test of their own.
19. `_typos.toml`: the planted mistakes in `tests/support/falsely_clean` (never-falsely-clean) made the job "Spelling" fail with 11 errors. The folder is on the list of such tests now.


Two more repairs were on this branch and are gone, because the batch took them or made the same ones: the table of `src/fmt/depth.rs` within the lint rules (7499aa58d), its test only with the scripts it is for (307c5f657). The stack overflow of `rasp deadcode` with a deeply nested `tsconfig.json`, which came with the merge of main, was found here and there at the same time (3a2edfc89), and so was the lint fault in the test of that commit (8d70f7d00).

The commits in between that only write this report belong to no repair.

## State

- Base: origin/wip-land-74 at 8d70f7d00, on main 9266c924f. origin/land-74 did not exist.
- speed-parity is not in the batch, by decision of its landing session, and was not part of this review. never-falsely-clean is in it (merged at acb80a5be; the later commits of its branch only merge main and change the stand-in of cargo, which the batch did itself in 3dc118248).

## What was read

- Every changed line of the batch against main, in the pieces as they came in: migrate-far, any-system, i18n-schema-env-far, watch-first-look, fuzz-all, huge-projects, ci-minutes, never-falsely-clean, the own commits of the landing session, and each resolution of the merges of train-69, main and never-falsely-clean, compared with what git alone would have made of it. The resolutions keep the stricter side.
- The seeds of the fuzz tests as a list of names, not one by one.
- With Windows and macOS in mind: the changed tests that start `cp` or need a mode of a file are limited to Unix or Linux. Clippy ran over all code for both systems.

## CI after ci-minutes: every check still runs

- Steps, by reading both forms of every workflow: each step that ran before runs now, on ubuntu, macos and windows. The doc tests moved into the jobs that build, and a failure there makes `Test (<system>)` fail. GitHub counts a skipped job as passed; "rasp checks itself" and "Site build" are skipped after a failed build, and then `Test (ubuntu-latest)` is the one that fails.
- Tests, by running, on the batch before main came in a second time: `cargo nextest list` as the old CI builds it and the list from the archive of the new CI held the same 9392 tests, no difference in either direction.
- Against main now: no test function of main is missing in the batch, 157 names are new, one of them only for Windows and macOS.
- The two halves (`slice:1/2`, `slice:2/2`) were run as the new CI runs them, and `scripts/test-parts.py` got the results: it named exactly the tests that had failed. With only one half it named every test of the other, so a lost half cannot pass.
- `actionlint` is clean on all workflows.

## Tests

All on the final state (base 8d70f7d00 with every repair), in this container (Linux, 4 cores), with the parity tools:

| Run | Result |
| --- | --- |
| Whole workspace in two halves as in CI, without CI variables | 9581 of 9582 passed, the other one is a fault of my setup, see below |
| The same with `CI=true` and `GITHUB_ACTIONS=true` | @@CIRUN@@ |
| Doc tests | @@DOC@@ |
| Formatters with 400 random cases, as the step "Fuzz the formatters" | @@FUZZ@@ |
| New tests (156 but the table), 30 times on idle cores | no failure |
| New tests (156 but the table), 30 times with 12 busy loops on 4 cores | no failure |
| `no_cell_of_the_table_is_falsely_clean` (38 s each) | @@TABLE@@ |
| Not as root: hostile_project, honest_files, honest_options, never_falsely_clean, killed_runs, i18n_kept_files, i18n_written_files | 114 of 114 passed |
| Not as root: every other test file and module that takes a permission away | 1440 of 1441 passed, the other one is a fault of my setup, see below |
| `scripts/test-install-sh.sh sh bash`, not as root | 52 of 52 passed |

Checks, all without a complaint: `cargo fmt --all --check`; clippy as in the job "Format and lint" (workspace, the oxc crates, and `scripts/clippy-elsewhere.py`, which is clippy over all targets for x86_64-pc-windows-msvc and aarch64-apple-darwin); the tests of a build without the optional languages; the tests of the scripts, of `eval` and of the action; `scripts/check-version.sh`; `scripts/licenses.py --check`; typos; actionlint; `rasp --deny-warnings` and `rasp fmt --check` on rasp itself. The site was built once (262 pages), before never-falsely-clean and the second merge of main.

Old and new binary on real trees (JavaScript, Python, Ruby, C): `deadcode`, `lint`, `check` and `i18n check` print the same, `deadcode` over 2210 lines.

### Every test that failed at any time, and why

- `deep_configs_and_scripts_do_not_crash_deadcode`: a real fault of the merge of main, repaired in 3a2edfc89.
- `a_run_killed_...` in `tests/killed_runs.rs`: a real fault, repair 12.
- `an_open_winget_pull_request_moves_after_a_failure_half_way`: comes from main. The test calls `git config --global` with its own HOME, but I had set `GIT_CONFIG_GLOBAL` for all tests, so tests that ran at once wrote into one file. Without that variable, as in CI, `tests/release_steps.rs` passed 30 of 30 times. A developer who has that variable set would get the settings of the test in their own file; main should take the variable away in that test.
- `a_project_moved_away_and_replaced_is_not_answered_for_the_old_one`, only in the run without root: the test moves a folder from the repository to `/tmp`, and in that run the repository was a mount of its own. It passes otherwise and takes no permission away.
- 4 tests of `rasp-cli::agents`, once: the container signs commits with a helper that failed for a moment. They passed when repeated.
- 35 tests in the first run without root: `target/tmp` and the file with the certificates were missing in my copy.
- `marks_that_never_close_take_little_work`: a fault of the batch in an older state, repaired there.
- One parity test for Python and one for `dnf`: tools that were missing in this container.
- New tests of mine that I had written wrong at first: `extract` with control codes, the notes of a command, the names on GitHub.

## Speed

`scripts/bench.py count`, binaries built as in the job "No command gets slower", base main 9266c924f. The head was built with 82c7145db^, one commit before the last merge; after it only the reading of comments in JSON settings changed.

| Command | plain | `GITHUB_ACTIONS=true` |
| --- | --- | --- |
| start | +0.1% | +0.1% |
| check cold | +0.0% | +0.0% |
| check warm | +0.0% | +0.1% |
| fmt cold | -1.1% | -1.1% |
| fmt warm | -13.1% | -13.2% |
| fmt rust | -0.0% | -0.0% |
| lint cold | +0.2% | +0.2% |
| lint warm | -0.7% | +0.6% |
| spell cold | +0.5% | +0.5% |
| spell warm | +0.7% | +0.7% |
| grep | -0.1% | -0.0% |
| files | -0.6% | -0.3% |
| loc | +0.0% | +0.0% |
| lint | +0.3% | +0.3% |
| lint one | +0.0% | +0.0% |
| long line | +0.1% | +0.1% |
| python lint cold | -0.0% | -0.0% |
| python lint warm | -0.0% | -0.0% |
| python fmt cold | +0.5% | +0.6% |
| python fmt warm | +0.8% | +0.8% |
| deadcode js | -9.0% | -9.0% |
| deadcode python | -76.6% | -76.6% |
| audit web | +0.0% | +0.0% |
| i18n check | -0.9% | -0.9% |
| schema check | -8.9% | -8.9% |
| run warm | +0.1% | +0.1% |
| plan | +0.1% | +0.1% |
| ci import | -0.0% | -0.0% |
| doctor | +0.3% | +0.3% |
| watch | -24.7% | -24.7% |
| binary bytes | +1.1% | +1.1% |

Nothing is above 1% but the size of the program (+1.1%: the readers and messages of migrate, i18n, schema and env are new code). `deadcode python` and `watch` gain from huge-projects, `fmt warm` from its listing of folders.

One price that the benchmark does not show: repair 9 reads a CSS or SCSS file once more before it is parsed. For a file of 0.7 MB that was 2.0% of `rasp fmt` with my first form; the loop that is here needs half as much (measured on the function alone).

## What could not be tried

- Windows and macOS: only clippy for both and reading.
- `cargo check --all-targets --target x86_64-pc-windows-msvc` needs the compiler of Microsoft for one dependency (psm). The clippy run for Windows covers the same code.
- The steps of CI that start the published action, the job with the app, `scripts/check-recipes.sh` (needs a release archive), the containers of `install.sh`. "Crates package" does nothing for a version that is on crates.io already.

## Left as it is, on purpose

- A source text with escaped markup (`&lt;b&gt;`) gets raw tags in Android translations, as on main.
- `rasp lint --output-format github` and `rasp check --format github` write the path of a file as it is, because GitHub reads it as data. `rasp fmt --diff`, `rasp grep` and `rasp files` stay exact.
- `rasp i18n extract --check` now also fails for texts below a namespace that is built at runtime (part of repair 10).
- Some older readers of comments (`src/deadcode/js/blocks.rs`, `src/tools/sql/dialect`) let `/*/` end its own comment, as `src/deep_json.rs` did until 3a2edfc89. They are the same on main, so they are not part of this batch, but they are worth a repair.
- A run with findings and with files that were not checked names those files only when nothing else fails the run (c8667d1fb). Its exit code is not 0, so nothing is called clean.
