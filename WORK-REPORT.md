# land-74: the last batch before the next release

**Unfinished. This session was stopped before its last tests, so there is no line LAND READY. Read "State when the session was stopped" first.**

Base: main at 4678f0d3a, merged in dbd95126e. It holds train-67-2, train-68, train-69 and train-70.

## State when the session was stopped

Done on the last code (dbd95126e):

- 1143 tests of the areas where main and this batch met pass, among them the table of never-falsely-clean, `hostile_project`, `honest_files`, `honest_options`, `daemon` and `nested_files`. They ran as root and without a separate run with CI=true.
- The first two clippy calls end without a finding. The third, for rasp-oxlint, did not count: the command was put together wrongly and also built the tests of rasp-oxc-language-server, which CI leaves out and which do not compile that way. So the call of CI for rasp-oxlint is still to do; it was clean at 67d6ae4ab. `scripts/clippy-elsewhere.py` did not run on this code; it was clean before the walk with one thread and before the last merge of main.

Not done on the last code:

- **The whole workspace.** Run 6 (67d6ae4ab, before main 4678f0d3a) had 9563 of 9564 tests passing; the one failure is repaired, see `deep_configs_and_scripts_do_not_crash_deadcode` below. Run 7 was stopped by me after about 3,285 of 9,567 tests without a failure, because main had moved.
- **30 runs on idle and 30 on busy cores.** On busy cores 30 of 30 runs of 156 tests passed, before the walk with one thread, its test and main 4678f0d3a came in. The table was not in that list. On idle cores there are only 3 runs, of older code. `a_config_whose_rubocop_never_ends_leaves_the_others_checked` passed 30 times on busy cores, never 30 times on idle ones.
- **The instruction count.** Against main 9266c924f, before the walk with one thread: between -76.6% (`deadcode python`) and +1.0% (`spell warm`), binary +1.1%. Together with train-70: at most +1.5% (`python fmt warm`), whose cause was not looked for. Of 24 commands that the script does not count, `i18n extract` has +1.5% (the count of repeated keys in `flatten` of `src/i18n/formats.rs`) and `doctor --format json` +1.3%; neither was repaired. `can_walk_at_once` starts threads as a trial before `loc`, `deadcode` and `i18n` walk, and that cost was never measured.
- **The runs without root and with CI=true.** All passed on 7b4391ec6, before never-falsely-clean went in, except one failure of `odd_folders` that is repaired. The table never ran without root.
- **The build without optional languages:** 1148 tests passed before the walk with one thread and main 4678f0d3a.
- The names of the tests were compared with every side before main 4678f0d3a (none missing); the comparison after it was cut off.
- The site build, the documentation tests, `fuzz_fmt` with more cases and `cargo deny` did not run at the end. macOS and Windows cannot be run here, and `cargo check` for Windows stops in build scripts that need C headers of Windows.

The branch review-74-fixes (newest state on wip-review-74-fixes) holds repairs from a review of this batch. Only two of them are here, for the spelling check and for the format of `i18n.astro`. It conflicts with this branch in `_typos.toml` only.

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
| never-falsely-clean | acb80a5be | WORK-REPORT.md on never-falsely-clean |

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
- My first repair of those counts compared every byte with 46 patterns. Without optimization that made `marks_that_never_close_take_little_work` fail, and in the release build it alone cost `lint warm` 1.6%. It is a table now (24 instead of 500 ns for a byte without optimization, 0.53 instead of 0.73 ns with it), a long script is counted once instead of twice, and it is weighed in pieces of 1,024 bytes until the rest can no longer matter. Test: `a_long_script_is_weighed_in_pieces_like_a_whole`.
- huge-projects lists a folder once instead of asking for 28 settings files by name, but it compared every entry with all 28 names: 2.5% more instructions for `python fmt warm`. The first letter decides now for nearly every entry, and a folder is listed only up to 64 entries: with more than about 45 it is cheaper to ask for each name (512 entries: 107 µs for the list, 9 µs for the questions). Test: `every_settings_file_starts_with_one_of_the_first_letters`.
- `stop_does_not_wait_for_a_run_in_the_background` in `tests/daemon.rs` (came with train-69, in main now) failed once in a full run: four times "no run in the background". The daemon is right, the test looked too late. The run that it wanted to freeze starts 4 ms after the client and lives only about 55 ms, because it reuses what the client has just saved, while one `pgrep` takes 10 to 40 ms on busy cores. Now the test changes 40 files and freezes the run with which the daemon renews its answer by itself. Nothing is saved for that one, so it lives for seconds. Eight copies at once on busy cores all pass in the first of four rounds.

- `rasp i18n check` built a pattern for Ruby symbols in every project: 11.1% more instructions. It is built only for Ruby now, and the other patterns only for a text that may match.
- `tests/odd_folders.rs` failed once with "Text file busy": a test copied the program and started it while another test's child still held it open for writing. `cp` copies it now, also in `tests/hooks.rs`.
- The build without optional languages did not compile, because a test of the scripts had no `cfg(feature = "js")`.
- never-falsely-clean: its stand-in for cargo names what it built now, because any-system calls a run of clippy without artifacts incomplete. The list of files that were not checked is printed only when nothing else makes the run fail; otherwise `files_that_are_not_built_here_are_checked_without_types` failed. Its conflicts were in `src/pipeline/exec.rs` and `src/tools/php.rs`, where `run_mago` gets the environment as an argument.
- `deep_configs_and_scripts_do_not_crash_deadcode` failed in run 6: `chain` in `src/deadcode/js/tsconfig.rs` (from train-68) read a `tsconfig.json` without the limit for deep nesting and overflowed the stack. It uses `src/deep_json.rs` now.
- `src/deep_json.rs` and `src/migrate/eslint.rs` took `/*/` for a whole comment. `/*/ " */` and 200,000 brackets in `biome.json` ended rasp with a stack overflow. Test: `a_comment_does_not_end_with_its_own_star`.
- When only some threads of a walk can start, the walker waits for the missing ones for ever; the release build aborts. The table hung at its limit of 600,000 kB once the program had grown by 8 MB. `deadcode`, `i18n` and `loc` walk with one thread then (`can_walk_at_once` in `src/survey.rs`). Test: `a_walk_ends_when_only_some_of_its_threads_can_start`, which hangs without the repair. The pool of rayon still ends `deadcode` and `i18n check` with a panic when it cannot start; land-65 has a way to name that. `discover_configs_in_tree` of rasp-oxlint is not guarded.

## Not in

**speed-parity**: no line FIX READY was seen (last state looked at: wip-speed-parity 5fe05174c). It conflicts in `src/fmt/mod.rs` and `src/spell.rs`. In `to_format` the sizes that huge-projects reads with every thread stay, and `python_file` gets the closure `|path| starts.contains(path)`. In `src/spell.rs` the `places` of huge-projects stay, and speed-parity adds only its groups of folders. It drops the test `a_named_python_file_stays_as_it_is_when_no_thread_can_look_for_it` on purpose, for two others.

## Trial merges with the other batches

The table below was made before main held train-68 and train-70, so its states are old. The last look, at bc033bb96 against main 9266c924f, found these files in conflict because of this batch:

- train-75 (4878ca8e9), merged in full and compiled: `twice.yml`, `init.ts`, `static_audit.rs`, `cli.rs`, `deadcode/js/mod.rs`, `engine.rs`, `migrate/eslint.rs`, `schema/mod.rs`, `strict.rs`, `tools/rust.rs`, `tests/config_migrate.rs`, `tests/env_files.rs`. Those of train-70 among them are settled here. For the rest: in `deadcode/js/mod.rs` the parallel loop stays and records `dev_only`; in `cli.rs` and `strict.rs` both `name_left_out` and `name_the_way_out` stay; `crates/rasp-shell/**` goes into both lists of `candidate.yml`. Its tests on the joined code did not finish: the table hung, which led to the repair above.
- wip-land-65 (8cf91cc83): 27 files, now also `i18n/discover.rs`, `survey.rs` and `deadcode/js/mod.rs`. Its `survey::files_below` has the same name and purpose as the one here; keep that of land-65.
- wip-land-72 (1b0196d0e): 17 files. wip-land-73 (80eab607b): `deadcode/rust.rs`. land-71 (4b4961e7f): the two `keep_code` files.


land-67 and land-69 came into main with train-69, so they are part of this batch. Every other batch was merged with main and with this batch; conflicts that a batch already has with main alone are left out, because this batch does not cause them. WORK-REPORT.md conflicts with every batch and does not land.

| Merged with | Files that conflict because of this batch |
| --- | --- |
| train-69 (5ee8a9d10, merged and in main) | `DIVERGENCES.md`, `crates/rasp-ruby/src/cop.rs` |
| train-68 (0b0a212e4, merged in full, compiled, tested and measured) | `install.sh`, `deadcode/glob.rs`, `deadcode/js/mod.rs` and `plugins.rs`, `tools/php.rs` |
| wip-land-65 (b969f8c6e) | `ci.yml`, `fuzz.yml`, `rasp-oxc-linter/src/lib.rs` and `service/mod.rs`, `rasp-oxlint/src/walk.rs`, `rasp-write/src/lib.rs` and `spare.rs`, `mcp.ts`, `languages.astro`, `child.rs`, `deadcode/python/mod.rs`, `doctor/engines.rs`, `engine/walk.rs`, `i18n/mod.rs`, `schema/mod.rs`, `spell.rs`, `survey.rs`, `tools/ruby_follow.rs`, `tests/ci.rs`, `tests/refused_threads.rs` |
| wip-land-68 (6c8c2a0dc) | `install.sh`, `check.ts`, `deadcode/js/plugins.rs` |
| wip-land-70 (c80fe5d3f) | `deadcode/python/mod.rs`, `engine.rs`, `tools/rust.rs`, `tests/config_migrate.rs`, `tests/env_files.rs` |
| wip-land-71 (4b4961e7f) | `rasp-ruby/tests/keep_code.txt` and `keep_code_corrected.txt` |
| wip-land-72 (e1e7844ef) | parity-tools action, `ci.yml`, `doctor.ts`, `doctor/engines.rs`, `fmt/discover.rs`, `i18n/check.rs`, `i18n/usage.rs`, `tools/java.rs`, `tools/php.rs`, `tests/fuzz_fmt.rs` |
| wip-land-73 (d10aeacdd) | none |
| wip-land-75 (64261570a) | `twice.yml`, `install.sh`, `init.ts`, `deadcode/glob.rs`, `deadcode/js/mod.rs` and `plugins.rs`, `tools/php.rs`, `tests/honest_options.rs` |

How both sides stay in force:

- **train-69, `cop.rs`**: a correction is left out when a comment would go, for every cop that is not about comments (this batch), and a comment without text is no loss (train-69). So the first lines are `if !self.keeps_code() || self.comments.is_empty() || self.def.is_about_comments() { return false; }`, and the chain below keeps the filter `!comment.trim_matches(['#', ' ']).is_empty()`. `DIVERGENCES.md` takes the sentence of this batch.
- **train-68** (land-68; land-75 stands on it and has the same conflicts). huge-projects and train-68 both made the search for unused code in JavaScript cheaper, partly with the same idea:
  - `deadcode/glob.rs`: the form of train-68 (`Glob(Arc<Translated>)`, compiled only for a path in its folder, and `expression`). `Patterns` holds `Vec<Glob>`, and so does `glob: Option<Glob>` in `fmt/discover.rs`. The test `a_pattern_is_built_once` stays with `Arc::ptr_eq(&a.0, &b.0)`.
  - `deadcode/js/plugins.rs`: `enabled_by` of train-68 with its question about `netlify` and `vercel`. The field `enabling` and its test `plugins_share_the_expressions_that_enable_them` go, because nothing reads the field any more; `an_enabler_reads_as_its_pattern` checks the new way.
  - `deadcode/js/mod.rs`: the loop over the workspaces stays parallel (huge-projects), with `find_configs(.., true)`, `vitest_projects` and `VUE_COMPILERS` of train-68 inside. `Folders` of train-68 remembers the package of each folder and holds the `Dirs` of huge-projects, which the ancestors of a workspace also need. `Inputs` gets a field `layout: exports::Layout`, and the loop that collects the inputs pushes it into `layouts` in the order of the workspaces. Both tests about the owner of a file stay.
  - `tools/php.rs`: `corrected(dir, ..)` of this batch with `oldest`, `keeps_the_rest` and the codes of train-68; the path is `canonicalize(dir.join(&source.path))`.
  - `install.sh`: the folder is made with the fallback of any-system, then `new=""` and the `trap` of train-68.
- **The hook of the linter**, where land-65, land-72 and land-73 change the same two lists of names: all names stay. `refuse_scripts_with` of land-72 serves the same purpose as `leave_files_with`: ask its question in `depth::is_script_too_deep`. `leave_out_unread_files_with` of land-73 (videos named `.ts`) is another purpose and stays beside it.
- **land-72, versions of the tools**: ci-minutes moved the steps of `.github/actions/parity-tools/action.yml` into `scripts/install-parity-tools.sh`. The checksums and `OLDER_RUBOCOP_VERSION` of land-72 belong into the functions there, the action keeps its short form. The `git fetch` and `git checkout FETCH_HEAD` of its `ci.yml` become the `git worktree add --detach ../base` of this batch.
- **land-72, `fmt/discover.rs`**: both sides had the same idea, list a folder once instead of asking for each name. One `present` is enough. That of this batch looks at the first letter and has the limit where listing stops being cheaper (64 entries); land-72 also needs its `pub(crate)` for `BIOME_FILES`.
- **land-65 and land-75, `ci.yml`, `fuzz.yml`, `twice.yml`**: the jobs keep the form of ci-minutes. New steps go into the build job or into the steps of the parts. A path that `twice.yml` gets under `pull_request` goes into both lists of `.github/workflows/candidate.yml`.
- **land-65, the walker**: it reads folders with `rasp_grep::ignore`. Its type names replace `ignore::` everywhere. In `survey.rs` the lines about `rasp_write::refusal_in_walk` stay, and `tools/ruby_follow.rs` keeps the walk over all cores of huge-projects, with `rasp_write::list` of land-65 for reading a folder in `links_and_folders_in`.
- **land-65, `spell.rs`**: the settings are read once for each settings file into `places` (huge-projects). Its question whether a settings file moved while it was read (`is_in_doubt`) goes over the folders of `places`, and with doubt the cache stays closed.
- **land-65, `doctor/engines.rs`**: `filter_map` with `unused_for_everyone` stays, the new reader of land-65 and land-72 for failures goes above it.
- **land-65, `tests/ci.rs`**: the limits of the train (500 s and `sleep 600`) are the newer ones.
- **land-70, `engine.rs`**: `below`, then `below_shown`, then the path without the long form of Windows.
- **land-70, `migrate/eslint.rs`**: both sides read an `.eslintrc` as YAML without comments. One `without_comments` is enough; take the one of land-70 only together with `crate::deep_json::from_str`.
- **land-70, the tests**: both files hold different tests. Keep all, with the helper `check` of one side renamed.
- **land-71, `keep_code.txt`**: different cases, keep all. `tools/rust.rs`: its statements stay, and `run.doubt_an_empty_answer(&output, packages);` goes below them (land-70 also changes these lines).
- **land-72, `i18n/check.rs` and `usage.rs`**: `Reading` and `Matcher` of i18n-schema-env-far stay, `scan_regex` gets the original text of land-72 as one more argument.

## Tested earlier

- The 59 new or changed tests of the first three branches: 30 runs on idle and 30 runs on busy cores, no failure.
- Whole workspace at f9a3d00f7: 9271 tests. 13 tests of `swift_parity` failed because the folder of SwiftLint in the container was empty; with the tool in place they pass. `a_temporary_folder_that_is_missing_does_not_stop_the_audit` failed because its site had no page; it has one now, passes, and fails without the repair in `src/child.rs`.
- Instruction count at f9a3d00f7 against main: every command between -0.7% and +0.3%.
