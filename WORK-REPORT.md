# land-74: the last batch before the next release

Work in progress. Base: main at ca7944cbe with train-67-2 at 02b0571da merged into it.

## What went in

| Branch | Commit | Report |
| --- | --- | --- |
| migrate-far | 759dbfedf | WORK-REPORT.md on migrate-far |
| any-system | 698a61a31 | WORK-REPORT.md on any-system |
| watch-first-look | b9bd10316 | WORK-REPORT.md on watch-first-look |
| i18n-schema-env-far | b22057c16 | WORK-REPORT.md on i18n-schema-env-far |
| fuzz-all | 3a2d1fe5a | WORK-REPORT.md on fuzz-all |
| ci-minutes | 55660dece | WORK-REPORT.md on ci-minutes |
| huge-projects | e6a99adaf | WORK-REPORT.md on huge-projects |

## Conflicts, and how both sides stay in force

- migrate-far stands on options-honest, whose content came to train-67-2 in a newer form. The merge took only the own work of migrate-far (its first commit after options-honest up to its merge of main), so the newer form of options-honest stays. The one commit after that merge, `byte_range` in `src/python_lean.rs`, was in the train already.
- `src/migrate/eslint.rs`: an `.eslintrc` is read with the limit for deep nesting (train) and, when it is no JSON5, as YAML without its comments (migrate-far). `src/migrate/mod.rs` reads `biome.json` with the same limit, which migrate-far did not know.
- `src/engine.rs`, `relative`: a path below a folder whose name is not UTF-8 is shown short (any-system), and a path that is not below the project is shown without the long form of Windows (train).
- i18n-schema-env-far stands on options-honest too. Only its own work was taken: first its commits up to 13fb04770, then those after its merges of main. `src/hooks/git.rs`, `src/hooks/run.rs`, `src/i18n/mod.rs` and `src/i18n/check.rs` conflicted where it carried the older form of options-honest or of main; the form of the train stays there.
- fuzz-all and the train both brought a limit for deep nesting. One of each stays:
  - Settings in JSON are read by `src/deep_json.rs` (fuzz-all, 500 levels) everywhere. The `json5` of `src/fmt/depth.rs` (train) is gone, and its callers in `src/migrate/mod.rs` and `src/migrate/eslint.rs` use the other one. The message holds the words that the tests of both sides look for: "nested more than 500 levels deep, too deep to read".
  - `src/fmt/depth.rs`: `is_script_deeper_than` with the quick count `most_levels` stays as it is in the train. The function of fuzz-all with the same purpose for chains of operators is called `is_chain_longer_than`. Both use one helper, `levels`, and the scanner has one field `limit`.
  - The linter has one hook that leaves a file out, `leave_files_with` of the train. The second one of fuzz-all (`refuse_texts_with` in `crates/rasp-oxc-linter`) did not go in. `src/oxlint.rs` asks both questions in the one hook, so a script that either side refuses is refused.
  - The price that fuzz-all names stays: a script with a chain of more than 1,000 `else if` or 12,000 operators is named as not checked, with exit code 2, also where the release build could have read it.
- ci-minutes touched no line that the others changed, except in WORK-REPORT.md. The tools for the parity tests are now in `scripts/install-parity-tools.sh`: a version that another batch changes in `.github/actions/parity-tools/action.yml` belongs there.

- huge-projects:
  - `src/deadcode/js/plugins.rs`, `src/deadcode/python/mod.rs` and `src/i18n/usage.rs`: its patterns that are built once, and its one copy of a path for all uses in a file, stay, with the newer rules of the train and the `Matcher` of i18n-schema-env-far around them.
  - `src/doctor/fingerprint.rs`: the code is that of huge-projects. Its test measured time by the clock, the train had turned the same test into one that compares growth (`tests/support/growth.rs`). The form of the train stays and runs over the code of huge-projects.

## Faults found in the joined code, and fixes

- `rasp init --ci github` (migrate-far) asked git for the default branch without the function `look`, so settings of the project were not turned off. It uses `look` now, and `the_git_settings_of_a_project_start_no_program` runs the command.
- The folder of the Lighthouse worker was still made in the folder that TMPDIR names, also when that is missing (any-system repaired the other places). Test: `a_temporary_folder_that_is_missing_does_not_stop_the_audit`.
- `src/i18n/splice.rs` (i18n-schema-env-far) counted all lines of a YAML catalog again for every item of a list. It goes on from the last item now. Test: `the_items_of_every_list_are_counted_from_zero`.
- The quick counts of fuzz-all, which decide whether a script may hold a very long chain, missed every chain with a comma or a semicolon in its brackets or comments. In the joined code 60,000 times `for(;;)`, `if(a,b)`, `(a,b)=>`, `a(b,c)**` or `a/*,*/*` still ended `rasp deadcode` and `rasp i18n check` with a stack overflow, and `rasp lint` was saved only by the limit of the train. Now the count of the train, which is never lower than the real depth, decides for the chains (`src/fmt/depth.rs`). Chains of `==`, `<=`, `>=` and `<<` count too, and `class extends class extends ...` counts as nesting, which had ended `rasp fmt` on main as well. Tests: `a_chain_with_commas_and_semicolons_is_found`, more shapes in `tests/nested_files.rs`, more words in `a_script_is_never_deeper_than_its_estimate`. 50 shapes with 60,000 levels were run through lint, deadcode, fmt, i18n check and i18n extract: no crash.

- My first repair of those counts compared every byte with 46 patterns. Without optimization that made `marks_that_never_close_take_little_work` fail, and in the release build it alone cost `lint warm` 1.6%. It is a table now (24 instead of 500 ns for a byte without optimization, 0.53 instead of 0.73 ns with it), and a long script is counted once instead of twice.
- huge-projects lists a folder once instead of asking for 28 settings files by name, but it compared every entry with all 28 names: 2.5% more instructions for `python fmt warm`. The first letter decides now for nearly every entry. Test: `every_settings_file_starts_with_one_of_the_first_letters`.

## Trial merges with the other batches

train-69 (8095b7629) holds the content of land-67, land-68 (in part) and land-69 in the form that lands. So the trial was made in two steps: this batch with train-69, and then each batch on top of both. Every conflict of the second step that train-69 alone has with that batch is left out here, because this batch does not cause it.

| Merged with | Files that conflict because of this batch |
| --- | --- |
| train-69 (8095b7629) | `DIVERGENCES.md`, `crates/rasp-ruby/src/cop.rs` |
| wip-land-65 (9661a00fe) | `ci.yml`, `fuzz.yml`, `Cargo.lock`, linter `lib.rs` and `service/mod.rs`, `rasp-oxlint` `Cargo.toml` and `walk.rs`, `rasp-ruff/src/discover.rs`, `rasp-write` `lib.rs` and `spare.rs`, `mcp.ts`, `languages.astro`, `audit/static_audit.rs`, `child.rs`, `deadcode/python/deps.rs` and `mod.rs`, `deadcode/rust.rs`, `doctor/engines.rs`, `engine/walk.rs`, `i18n/discover.rs` and `mod.rs`, `schema/mod.rs`, `spell.rs`, `survey.rs`, `tools/cfamily.rs`, `tools/mod.rs`, `tools/php.rs`, `tools/ruby_follow.rs`, `tests/ci.rs`, `tests/refused_threads.rs` |
| wip-land-67 (bcba41189) | `ci.yml`, `fuzz.yml`, `rasp-ruff/src/discover.rs`, `deadcode/js` (`binaries.rs`, `config.rs`, `mod.rs`, `tsconfig.rs`), `deadcode/python/mod.rs`, `engine.rs`, `fmt/depth.rs` and its tests, `fmt/discover.rs`, `i18n/mod.rs`, `migrate/eslint.rs`, `oxlint.rs`, `schema/fetch.rs` and `mod.rs`, `tools/cfamily.rs`, `tests/ci.rs`, `tests/watch/main.rs` |
| land-68 (99254c32d) | `install.sh`, `check.ts`, `deadcode/js/plugins.rs` |
| land-69 (cbbf51764) | `rasp-ruby/src/cop.rs`, `deadcode/js` (the same four), `fmt/depth.rs` and its tests, `fmt/discover.rs`, `migrate/eslint.rs`, `oxlint.rs`, `schema/fetch.rs` and `mod.rs` |
| wip-land-70 (7b2f3fa4d) | `cli.rs`, `deadcode/python/mod.rs`, `engine.rs`, `ruff_excludes.rs`, `tools/rust.rs`, `tests/config_migrate.rs`, `tests/env_files.rs` |
| wip-land-71 (3b8ada48b) | `rasp-ruby/tests/keep_code.txt` and `keep_code_corrected.txt`, `cli.rs` |
| wip-land-72 (178c82f02) | parity-tools action, `ci.yml`, `THIRD-PARTY.md` and `THIRD-PARTY-LICENSES.txt`, `doctor.ts`, `doctor/engines.rs`, `fmt/discover.rs`, `i18n/check.rs`, `i18n/usage.rs`, `ruff_excludes.rs`, `tools/java.rs`, `tools/php.rs`, `tests/fuzz_fmt.rs` |
| wip-land-73 (adc7ec307) | `deadcode/rust.rs` |
| wip-land-75 (ca82ba10b, just begun) | `twice.yml`, `THIRD-PARTY.md`, `cli.rs`, `strict.rs` |

How both sides stay in force:

- **train-69, `cop.rs`**: a correction is left out when a comment would go, for every cop that is not about comments (this batch), and a comment without text is no loss (train-69). So the first lines are `if !self.keeps_code() || self.comments.is_empty() || self.def.is_about_comments() { return false; }`, and the chain below keeps the filter `!comment.trim_matches(['#', ' ']).is_empty()`. `DIVERGENCES.md` takes the sentence of this batch.
- **land-67 and land-69, everything about depth**: they carry the older form of what the train has. Take the files of this batch. `src/deep_json.rs` stays the one reader of JSON settings, and the linter keeps the one hook `leave_files_with`.
- **land-72**, `refuse_scripts_with` in the linter: a third hook for the same purpose. Keep `leave_files_with` and ask the question of land-72 in its closure in `src/oxlint.rs`.
- **land-73**, `leave_out_unread_files_with`: another purpose (videos named `.ts`). Both hooks stay, in both lists of names. In `src/deadcode/rust.rs` the file is read with `crate::skipped::text` and the line `!crate::engine::is_special(&entry)` stays above it.
- **land-72, versions of the tools**: ci-minutes moved the steps of `.github/actions/parity-tools/action.yml` into `scripts/install-parity-tools.sh`. The checksums and `OLDER_RUBOCOP_VERSION` of land-72 belong into the functions there, the action keeps its short form. The `git fetch` and `git checkout FETCH_HEAD` of its `ci.yml` become the `git worktree add --detach ../base` of this batch.
- **land-65 and land-75, `ci.yml`, `fuzz.yml`, `twice.yml`**: the jobs keep the form of ci-minutes. New steps go into the build job or into the steps of the parts. A path that `twice.yml` gets under `pull_request` goes into both lists of `.github/workflows/candidate.yml`.
- **land-65, the walker**: it reads folders with `rasp_grep::ignore`. Its type names replace `ignore::` everywhere, and `.filter(|e| !crate::engine::is_special(e))` of never-falsely-clean stays in `deps.rs`, `deadcode/python/mod.rs` and `deadcode/rust.rs`, so that a named pipe stops nothing.
- **land-65, `spell.rs`**: the settings are read once for each settings file into `starts.places` (huge-projects). Its question whether a settings file moved while it was read (`is_in_doubt`) goes over `starts.places`, and with doubt the cache stays closed.
- **land-65, `refused_threads.rs`**: speed-parity and land-65 repaired the same fault. The two tests of this batch hold the one of land-65; keep all of them.
- **land-65, `watch/mod.rs`, and land-67, `tests/watch/main.rs`**: in `finish_job` the question is `says_nothing && self.shown == self.counts()` without `!first`. `mod first_look;` and `mod late_events;` both stay, each for unix only.
- **land-70, `cli.rs` and `ruff_excludes.rs`**: the calls `look::at` and `look::is_file` of speed-parity stay, the new argument `homes` of land-70 is added.
- **land-70, `engine.rs`**: `below`, then `below_shown`, then the path without the long form of Windows.
- **land-70, `migrate/eslint.rs`**: both sides read an `.eslintrc` as YAML without comments. One `without_comments` is enough; take the one of land-70 only together with `crate::deep_json::from_str`.
- **land-70, the tests**: both files hold different tests. Keep all, with the helper `check` of one side renamed.
- **land-68, `plugins.rs`**: `enabled_by(plugin, deps)` of huge-projects gets the question of land-68 about `netlify` and `vercel` behind it. `install.sh`: the folder is made with the fallback of any-system, the `trap` is that of land-68.
- **land-71, `keep_code.txt`**: different cases, keep all. `tools/rust.rs`: its statements stay, and `run.doubt_an_empty_answer(&output, packages);` goes below them.
- **land-72, `i18n/check.rs` and `usage.rs`**: `Reading` and `Matcher` of i18n-schema-env-far stay, the new lines of land-72 go into them.
- **WORK-REPORT.md** conflicts with every batch and does not land.

## Tested so far

- The 59 new or changed tests of the first three branches: 30 runs on idle and 30 runs on busy cores, no failure.
- Whole workspace at f9a3d00f7: 9271 tests. 13 tests of `swift_parity` failed because the folder of SwiftLint in the container was empty; with the tool in place they pass. `a_temporary_folder_that_is_missing_does_not_stop_the_audit` failed because its site had no page; it has one now, passes, and fails without the repair in `src/child.rs`.
- Instruction count at f9a3d00f7 against main: every command between -0.7% and +0.3%.
