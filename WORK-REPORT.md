# The next train: land-70 and the repairs of the reviewers on train-68 (JRV)

READY. `reviewed-70` merges into `main` (9266c924f) without a conflict. The whole suite passes on it, every repair of the reviews is in (see the table), and no test name of any part is missing.

## What is in

| Part            | Commit    | How                                                                                                                                                                                   |
| --------------- | --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `main`          | 9266c924f | merged; holds `train-68` as one commit with the same files                                                                                                                            |
| `train-68`      | f3e0a3d1d | merged                                                                                                                                                                                |
| review-67-fixes | 7e20e47f9 | merged; the files of its last commits are those that were here already, see below for 17101e98c                                                                                       |
| review-69-fixes | 23d8d4a6d | merged; the code is that of ed4a7b80e. Pushed twice, the second time as 13 commits on the new `main` with the same files (57af52c46 and wip-review-69-fixes 781244ad4 are in as well) |
| review-68-fixes | 2f7e3c5a3 | 4ea98e0ea is picked, 1b6235dae is in `train-68`; the rest are its report and merges of `train-68`, recorded without a change                                                          |
| land-70         | a85c83a0a | merged, the state after 7b2f3fa4d                                                                                                                                                     |
| review-70-fixes | 2e0e52c05 | merged; the code is that of cda7d701b                                                                                                                                                 |

`train-68` was rewritten while this work ran: c320a7bf4 held files of land-65 by accident and was replaced by d59353ade. The first merges were made on c320a7bf4, thrown away, and made again on d59353ade. The later states of `train-68` and `main` are merged on top. `train-68` now stands on the squashed `main`, so git saw no common history; its files were d59353ade plus one change of `scripts/first-run.py`, and exactly that change was taken (commit 038864b94, checked with a diff).

`review-70-fixes` was pushed a second time on a newer land-70. Its files, apart from its report, are the ones merged first; commit c7914a154 records the new commits. The commits in the table below are the new ones.

## Repairs of the reviews

### review-67-fixes

| Repair                                                                                                                                  | Commit                    | Test                                                                                                                                                                                                                                                                                 |
| --------------------------------------------------------------------------------------------------------------------------------------- | ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Say that an empty .gitlab-ci.yml holds no jobs instead of calling it broken YAML                                                        | 6f07efdb3                 | `an_empty_gitlab_file_has_nothing_to_run` in `tests/ci_import.rs`                                                                                                                                                                                                                    |
| Find a command that publishes behind one that rasp does not know, and follow tox and cargo aliases that call themselves without hanging | 2579c174a                 | `a_command_that_publishes_is_found_behind_one_that_rasp_does_not_know` in `tests/ci_import.rs`; `every_environment_that_a_bare_tox_runs_is_read` in `tests/ci_import.rs`; `commands_that_call_themselves_are_judged_quickly` in `tests/ci_import.rs`                                 |
| Turn off the programs of a submodule's git settings when rasp looks for changes                                                         | 405f22e83                 | `the_git_settings_of_a_submodule_start_no_program` in `tests/hostile_project.rs`                                                                                                                                                                                                     |
| Run a task again when an input whose name holds brackets, such as app/[id]/page.tsx, changes                                            | 29ebb35be                 | `an_input_whose_name_holds_brackets_is_read` in `tests/pipeline_inputs.rs`                                                                                                                                                                                                           |
| Compare paths in one spelling when a link or a setting may lead out of the project                                                      | 0f43c4ebb                 | `a_full_path_into_the_project_is_not_outside_of_it` in `crates/rasp-write/tests/inside.rs`; `a_full_path_may_lead_through_a_link_to_the_project` in `crates/rasp-write/tests/inside.rs`; `what_a_link_led_to_is_left_alone_in_every_spelling` in `crates/rasp-write/tests/inside.rs` |
| Escape what a project of scripts alone sends to the terminal in rasp lint                                                               | 07d78f7f2                 | `a_project_of_scripts_alone_sends_nothing_to_the_terminal` in `tests/hostile_project.rs`                                                                                                                                                                                             |
| Escape names and texts of a project in the reports of ruff, in rasp loc and in a diff on a terminal                                     | 340c50941                 | `a_project_of_python_alone_sends_nothing_to_the_terminal` in `tests/hostile_project.rs`; `a_change_is_shown_escaped_on_a_terminal_and_exact_in_a_pipe` in `tests/hostile_project.rs`                                                                                                 |
| Name the values that a rule level, workspaces, a pack or conventional may have                                                          | 38cc7950a                 | `a_value_that_may_have_two_shapes_is_refused_with_both` in `tests/config_wrong_values.rs`                                                                                                                                                                                            |
| Write no file outside of the folder when a key names one in rasp i18n split, and count the keys of each file                            | 021672704                 | `a_key_that_leads_out_of_the_folder_is_not_split` in `tests/i18n.rs`; `a_split_counts_the_keys_of_each_file` in `tests/i18n.rs`                                                                                                                                                      |
| Do not call a project clean when rasp i18n extract leaves strings to do by hand                                                         | 1c634891a                 | `a_string_that_extract_leaves_is_not_called_clean` in `tests/i18n.rs`                                                                                                                                                                                                                |
| Lint a script whose name is not valid UTF-8 instead of calling it clean                                                                 | 846cdeead                 | `a_script_whose_name_is_not_utf8_is_linted` in `tests/honest_files.rs`                                                                                                                                                                                                               |
| Compare the time of many arguments in a workflow with room for a busy machine                                                           | 8b0a620a0                 | `an_incomplete_check_is_always_reported` in `crates/rasp-ci/tests/workflows.rs`                                                                                                                                                                                                      |
| Say in plain words that a setting takes one of its names when it holds a number or a list                                               | f7bd78fe5                 | `a_value_that_may_have_two_shapes_is_refused_with_both` in `tests/config_wrong_values.rs`                                                                                                                                                                                            |
| Name the page or folder that rasp audit web cannot read, and leave no folder out without a word                                         | de8243fe0                 | `a_page_or_a_folder_that_cannot_be_read_is_named` in `tests/audit.rs`                                                                                                                                                                                                                |
| Do not call a project valid when rasp schema validate cannot list one of its folders                                                    | 347511bb0                 | `a_folder_that_schema_cannot_list_is_not_called_valid` in `tests/left_files_fail.rs`                                                                                                                                                                                                 |
| Do not call a project free of strings when rasp i18n extract cannot read a folder                                                       | 042c40221                 | `a_folder_that_extract_cannot_read_is_not_called_clean` in `tests/i18n.rs`                                                                                                                                                                                                           |
| Let a plain rasp i18n extract only warn about a folder it cannot read                                                                   | 17101e98c, here df0eec476 | `a_folder_that_extract_cannot_read_is_not_called_clean` in `tests/i18n.rs`, made longer; `only_a_command_that_judges_the_files_fails_for_a_closed_folder` in `tests/honest_files.rs`                                                                                                 |
| Look for control characters in many lines of output as fast as in one line                                                              | 749166ec0                 | `a_control_character_is_shown_beside_line_breaks_wherever_it_stands` in `src/style.rs`                                                                                                                                                                                               |
| Make a folder in a test of i18n the way clippy asks                                                                                     | 85dc826f3                 | clippy                                                                                                                                                                                                                                                                               |
| Write the place of an unread folder the way clippy asks                                                                                 | 607542a9b                 | clippy; `a_page_or_a_folder_that_cannot_be_read_is_named` in `tests/audit.rs`                                                                                                                                                                                                        |
| Read long output once when it holds no control character                                                                                | b24be7539                 | `a_control_character_is_shown_beside_line_breaks_wherever_it_stands` in `src/style.rs`; `scripts/bench.py count`                                                                                                                                                                     |
| Join the two tests for a control character the way clippy asks                                                                          | 6eeaa3ec3                 | clippy; `a_control_character_is_shown_beside_line_breaks_wherever_it_stands` in `src/style.rs`                                                                                                                                                                                       |

### review-69-fixes

| Repair                                                                     | Commit                                                      | Test                                                                                                                                                              |
| -------------------------------------------------------------------------- | ----------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Keep the word before a removed spread apart, and copies that fill holes    | 91d7559f8 (7d99dad7c before)                                | `a_repair_keeps_the_word_before_it_apart` in `tests/js_fix_keeps_meaning.rs`; `a_copy_that_fills_holes_or_reads_getters_stays` in `tests/js_fix_keeps_meaning.rs` |
| Join calls of push only on a variable that holds the array itself          | 594db5fa4 (c38e3af76 before)                                | `calls_of_push_on_a_part_of_an_array_stay_apart` in `tests/js_fix_keeps_meaning.rs`                                                                               |
| Tell a private field from a public one of the same name                    | 939a6bb1d (0c1a0c3e6 before)                                | `a_private_field_and_a_public_one_of_the_same_name_are_two` in `tests/js_fix_keeps_meaning.rs`                                                                    |
| Name the attribute data-a-1 in dataset as the browser does                 | d15e8d21a (9a45e3016 before)                                | `a_dash_before_a_digit_or_a_dash_stays_in_the_name` in `tests/js_fix_keeps_meaning.rs`                                                                            |
| Put names with escapes and no-break spaces in a selector as they are       | f2db8ccf0 (5f4dbd3de before)                                | `a_name_is_put_in_a_selector_as_it_is` in `tests/js_fix_keeps_meaning.rs`                                                                                         |
| Keep the semicolon of an empty export that the next line needs             | 20ef08274 (25deb3f80 before)                                | `the_end_of_the_statement_before_an_empty_export_stays` in `tests/js_fix_keeps_meaning.rs`                                                                        |
| Write no at behind new or in place of charAt                               | 8ede32d25adba9e64d19d68f22811b40bec19d67 (d9b4b0907 before) | `at_is_not_written_where_it_does_another_thing` in `tests/js_fix_keeps_meaning.rs`                                                                                |
| Show control characters in the names of plugin rules as text               | f385bb4cb (2e70ee241 before)                                | `the_name_of_a_rule_reaches_the_terminal_as_text` in `tests/oxlint_js_plugins.rs`                                                                                 |
| Read nested oxlint configs in the order of their paths                     | 3dae8d4a0 (899e89581 before)                                | `the_place_of_a_project_does_not_decide_what_a_plugin_of_a_parent_does` in `tests/oxlint_js_plugins.rs`                                                           |
| Keep a PHP variable behind a backslash in its string                       | 618d9be1c (a9bfd90ea before)                                | `a_variable_behind_a_backslash_stays_in_its_string_too` in `tests/fmt_php.rs`                                                                                     |
| Settle docstring code in the cells of a notebook in one run                | 25bc35f04 (307d6c5ec before)                                | `code_in_a_docstring_of_a_notebook_settles_in_one_run` in `tests/fmt_python_docstring_tabs.rs`                                                                    |
| Repair code whose block comment only changes its indentation               | 6eff2780e (676ec091b before)                                | `a_comment_that_only_moves_to_another_column_does_not_stop_a_repair` in `tests/js_fix_keeps_meaning.rs`                                                           |
| Keep the case of names in htm templates of files that load it with require | ed4a7b80e (02f904730 before)                                | `an_htm_template_keeps_the_case_of_its_properties` in `tests/fmt_js_layout.rs`                                                                                    |

### review-68-fixes

| Repair                                                                             | Commit                           | Test                                                                                                        |
| ---------------------------------------------------------------------------------- | -------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| Know a preset of Babel by its short name                                           | 1b6235dae, in `train-68` already | `a_preset_of_babel_is_used_by_its_short_name` in `tests/deadcode_used_by_tools.rs`                          |
| Send no control character of a name to the terminal in the warnings that still did | 4ea98e0ea, here 3aab2fca8        | `a_text_of_the_config_in_a_warning_sends_nothing_to_the_terminal` in `tests/honest_options.rs`, made longer |

### review-70-fixes

| Repair                                                                                         | Commit    | Test                                                                                                                                                                         |
| ---------------------------------------------------------------------------------------------- | --------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Run a cached step again when a file above it that it follows changes                           | e8b08fd7a | `a_cached_step_runs_again_when_a_file_above_it_that_it_follows_changes` in `tests/per_file_config.rs`                                                                        |
| Read a tsconfig for examples as a config                                                       | 4d4edabb7 | `a_tsconfig_for_the_examples_is_a_config` in `tests/deadcode_read_in_full.rs`                                                                                                |
| Remove no unused file that a script in another encoding names or that an unread one could name | 1f09b8e50 | `a_script_in_an_old_encoding_and_a_long_one_count_too` in `tests/deadcode_held_back.rs`; `nothing_is_removed_while_a_script_cannot_be_read` in `tests/deadcode_held_back.rs` |
| Keep a lefthook script whose command goes on over several lines                                | 5fdd19549 | `a_lefthook_script_that_goes_on_over_lines_stays_as_it_is` in `tests/hooks_migrate_meaning.rs`                                                                               |
| Find a private key in base64 of several lines                                                  | 52a3e8664 | `a_key_in_wrapped_base64_is_found_and_hidden` in `tests/check_private_keys.rs`                                                                                               |
| Report empty and quoted tables with doubled braces in TOML                                     | 5da4af67d | `a_table_with_doubled_braces_is_no_tag_of_a_template` in `tests/native_rules.rs`                                                                                             |
| Report a debug call after slashes in the text of a tag                                         | 8564fdcd7 | `slashes_in_the_text_of_a_tag_hide_no_debug_call` in `tests/native_rules.rs`                                                                                                 |
| Say that the folder of a project cannot be read when a glob for env files starts with a name   | d07bccfc8 | `only_an_unreadable_folder_that_a_glob_reaches_stops_the_check` in `tests/env_files.rs`                                                                                      |
| Start no program that a file name between quotes in a hook names                               | 66d4a99b3 | `a_name_in_quotes_starts_no_program` in `src/hooks/run.rs`; `a_file_name_between_quotes_starts_no_program` in `tests/hooks_run_meaning.rs`                                   |
| Name the ignore files and the unread files in the pages about pipelines and dead code          | 139482177 | documentation only                                                                                                                                                           |
| Spell the words in two new tests as the spelling check of CI wants them                        | cda7d701b | typos                                                                                                                                                                        |

The other repairs that the report of review-68-fixes lists came with `train-68`; each test that it names is on this branch.

The five points of land-70 and the guarantees of its report are in with their tests; two of its tests were changed: the one under "Where two sides disagreed", and `tests/env_files.rs`, which asks with another file name, see `src/env/mod.rs` below.

## Conflicts, and how both sides stay in force

- `crates/rasp-write/src/inside.rs`: `left_by` answers for writing and for reading. The place it compares goes through `settled`, the comparison of the review, so `\\?\C:\` and `C:\` are one spelling, and so is a folder behind a link such as `/var` on macOS. The reviewer resolved the same conflict on their own later (7e20e47f9); the result has the same meaning, and the other files of that merge are equal.
- `src/audit/static_audit.rs`, `src/schema/mod.rs`: the review's versions, which name each folder that cannot be listed and end with 2. `crate::skipped::walked` came with land-65 and is not in `train-68` any more, so there was nothing to join. When land-65 lands, its walk must hand out the errors as well and not only the files; a variant that takes a function for each error is enough.
- `tests/fmt_php.rs`, `tests/ruby_fix_keeps_programs.rs`, `tests/audit_fix.rs`: both new tests, both helper modules.
- `crates/rasp-ruff/src/lib.rs`, `src/python.rs`: the hooks have both `shown` (paths with `/`, then colours and patches of the tool) and `escaped` (names and texts of a project).
- `crates/rasp-write/src/workers.rs`: the check of land-70, which wants room for four times the stacks, with stacks of 64 MiB.
- `src/audit/mod.rs`: wrong options of Lighthouse are refused before the report folder is made. The check that a write stays in the project comes before both.
- `src/deadcode/js/mod.rs`: the list of tsconfigs is read once (base); a template is known by a whole word of its name (review 70).
- `src/deadcode/mod.rs`, `src/deadcode/js/named.rs`: what is held back carries the files and the unread files that could name them (review 70).
- `src/env/mod.rs`: each pattern that finds nothing is named (land-70). When no pattern finds anything there is the one general warning of the base instead of many. A name that ends like an example file and is not there gets a warning (base); any other name is an error (land-70). `tests/env_files.rs::an_example_that_is_not_there_is_an_error` therefore asks with `env.txt`, and the guide says so.
- `src/hooks/config.rs`: the text of the base, which names more values. `src/hooks/run.rs`: the base refuses an unknown hook first and lists the known ones, so the second check of land-70 could never run and is gone; `tests/hooks_run_meaning.rs` passes with it.
- `src/migrate/eslint.rs`: JSON with comments first, then YAML without comments, then YAML.
- `src/pipeline/cache.rs`, `src/pipeline/step.rs`: the walk of the base with `entries` and `folders` of land-70. One function lists the configs that a step depends on: every `rasp.toml` and `.raspignore` above it and, for a step with `inputs`, below it.
- `src/tools/shell.rs`: a script leaves the common run when it is no shell script (base: it stays as it is, with the reason) or when it may start with a dash (land-70: it is formatted alone).
- `site/src/pages/docs/pipelines.astro`: the texts of both.

## Where two sides disagreed

- Exports of an Astro page. A test of land-70 (`a_component_never_gets_an_export_in_its_markup`) wanted `rasp deadcode --fix` to take the word `export` away from an unused export of `src/B.astro`. The base never reports exports of `.astro`, `.svelte` and `.mdx` files, because their compilers read them (`prerender`, `getStaticPaths`), and has a test for that. The base stays, because it changes less and breaks no page. The test now expects the file as it was.
- `1b6235dae` of review-68-fixes (a preset of Babel by its short name) is in `train-68` already with its test.

## Faults that the merges brought or showed, and their repair

- `rasp i18n extract` without `--check` ended with 2 when it could not read a folder. That came with 042c40221 of review-67-fixes and went against `honest_files::only_a_command_that_judges_the_files_fails_for_a_closed_folder` of `main`, which asks for a warning and 0 from a command that judges nothing. Root reads closed folders, so only the run without root showed it. Now `--check` still ends with 2, the command alone warns and ends with 0, and neither says "no hardcoded strings" (df0eec476; the reviewer found the same later and repaired it the same way in 17101e98c, so the first version stayed; both tests, and two more lines in `i18n::a_folder_that_extract_cannot_read_is_not_called_clean`).
- The expectation for the Astro page above (3fbd09641).
- The second refusal of an unknown hook, which could never run (39d503838).
- `[rules] "ktlint/" = "off"` was refused as an unknown rule. The base refuses the name of a tool with nothing behind the slash; rasp itself reports a syntax error of Kotlin as `ktlint/`, and land-70 tests it. Neither branch alone fails. That one id is accepted now, `ruff/` and the like are still refused (dc495a76e; `unparsed_rules::a_file_that_a_linter_cannot_parse_is_told_whatever_the_rules_say`, `tests/honest_options.rs`).
- 4ea98e0ea of review-68-fixes prints warnings with `style::visible`. The list of warnings in `rasp env check`, which came with land-70, still used the older function and uses the same one now (in 3aab2fca8).

## Checks

All in a container with Linux, 4 cores and the tools of `.github/actions/parity-tools`, with `CI=true` and `GITHUB_ACTIONS=true`.

| Check                                                                                                                 | Result                                                                                                |
| --------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| `cargo nextest run` as in CI, part 1 of 3, on 33ff0c119                                                               | 3181 passed                                                                                           |
| Part 2 of 3, on 7142bb833                                                                                             | 3180 passed, 1 failed: `ktlint/` above; it passes since dc495a76e                                     |
| Part 3 of 3, on 366b06fc3                                                                                             | 3180 passed, 1 failed by the setup, see below; it passes in 6 of 6 runs and with the whole file again |
| `cargo test --workspace --no-fail-fast` on 89ccf39a4; every later commit but this report leaves all files as they are | 9543 passed, 0 failed, 14 ignored, in 753 test programs and the doc tests                             |
| Doc tests; `fuzz_fmt` with 400 cases for each language, on 89ccf39a4                                                  | pass                                                                                                  |
| `cargo nextest run --locked --no-default-features --bin rasp`                                                         | 1140 passed                                                                                           |
| `cargo fmt --all --check`, both clippy commands of CI, `cargo clippy --all-targets -- -D warnings`                    | clean                                                                                                 |
| `scripts/clippy-elsewhere.py` (Windows with MSVC and macOS, all targets)                                              | clean                                                                                                 |
| Tests of `scripts/`, `eval/` and the app token action, `licenses.py --check`, `check-version.sh`, typos               | pass                                                                                                  |
| `rasp --deny-warnings` and `rasp fmt --check` on this repository                                                      | clean                                                                                                 |
| Site build                                                                                                            | 262 pages                                                                                             |
| Names of all `#[test]` functions: 10507 here; compared with `main`, `train-68`, land-70 and the four review branches  | none is missing                                                                                       |
| `git merge-tree` with `main` and with `train-68`                                                                      | no conflict                                                                                           |

`cargo check --all-targets --target x86_64-pc-windows-msvc` alone needs a C compiler for Windows, which this container does not have. `scripts/clippy-elsewhere.py` brings a stand-in and checks the same code and more.

### As a user that is not root

The programs of the tests ran as a user without rights, in a copy that belongs to that user: `honest_files` 27 of 27, the unit tests of rasp 1335 of 1335, `daemon`, `watch`, `audit`, `audit_fix`, `i18n`, `env_files`, `left_files_fail`, `deadcode_held_back`, `deadcode_used_files`, `scoped_files`, `lint_locked_folder`, `mcp_unread`, `ci_unchecked`, `ci_import`, `ci_linters`, `fmt_unchecked`, `unchecked_files`, `unsaved_fixes`, `hard_links`, `hostile_trees`, `hostile_project`, `java_closed_files`, `cache_clean_together`, `clang_tidy_sources`, `foreign_group`, `honest_owner`, `hooks`, `per_file_config`, `honest_options`, `other_encoding`, `ruby_built_in`, `sql_dialects`, `sql_safety`, `dart_parity`, `dart_projects`, `rust_parity`, `buf_folders`, and `inside`, `replace` and the unit tests of rasp-write: all pass. `honest_files`, `honest_options`, `i18n`, `env_files`, `left_files_fail`, `audit`, `hooks`, `per_file_config`, `hostile_project`, `hostile_trees`, the unit tests of rasp and the Dart and Rust programs ran on the last code, the others on 33ff0c119 or 7142bb833, before the small repairs of this page. Two tests cannot run that way here and pass as root: one of `rasp-write::linked` mounts a small disk, and one of `rust_unchecked` starts the `cargo` that it was compiled with, which lies in the folder of root.

## Instructions, against `train-68` (0b0a212e4)

`scripts/bench.py count --limit 3` with `GITHUB_ACTIONS=true`, both programs built as in the job "No command gets slower":

```
command                     base            head   change
start                    2156989         2154902    -0.1%
check cold              38424632        38699300    +0.7%
check warm              19136634        19174360    +0.2%
fmt cold               359270897       356693270    -0.7%
fmt warm                32208007        32221062    +0.0%
fmt rust                33531984        33538955    +0.0%
lint cold              174993252       175153228    +0.1%
lint warm               59974854        59384629    -1.0%
spell cold             309470724       309347000    -0.0%
spell warm             209055619       209055927    +0.0%
grep                    12159748        12150537    -0.1%
files                   14345398        14333447    -0.1%
loc                     22269801        22268308    -0.0%
lint                   154452449       154656194    +0.1%
lint one                 4355659         4381456    +0.6%
long line              185553389       185514808    -0.0%
python lint cold       595145050       595258406    +0.0%
python lint warm        41657938        41658093    +0.0%
python fmt cold        705368478       705484598    +0.0%
python fmt warm         15563166        15764106    +1.3%
deadcode js            110693872       110607893    -0.1%
deadcode python        112290021       112235255    -0.0%
audit web               16009501        16004422    -0.0%
i18n check              92638521        92610663    -0.0%
schema check            31343586        31321371    -0.1%
run warm                45822494        45898726    +0.2%
plan                    45687428        45777466    +0.2%
ci import               58454161        58506755    +0.1%
doctor                  49592409        49917239    +0.7%
watch                  351328061       354091436    +0.8%
binary bytes           164262040       164594904    +0.2%
```

`python fmt warm` needs 1.3% more: `style::painted` looks at every line of the report of ruff for control characters. That is the repair 340c50941 of review-67-fixes, and nothing else grew in its profile. `lint cold` showed +1.2% in one earlier count and +0.1% in every later one, so that was the spread between runs.

## Every test that failed, and why

- `honest_files::only_a_command_that_judges_the_files_fails_for_a_closed_folder`, only without root: a fault of a repair, repaired, see above.
- `deadcode_read_in_full::a_component_never_gets_an_export_in_its_markup`: two sides disagreed, see above.
- `unparsed_rules::a_file_that_a_linter_cannot_parse_is_told_whatever_the_rules_say`: a fault of the joined code, repaired, see above.
- `docker::rules::options::tests::the_installed_programs_name_the_same_options`: the container. Its `dnf` ran with a Python that does not fit; it passes with Python 3.12.
- `doctor_github::a_refused_comment_still_leaves_the_check_run_and_the_exit_code`, once: the container. git signs each commit there through a server, and the server refused one. All 6 tests of the file passed right after.
- `release_steps::an_open_winget_pull_request_moves_after_a_failure_half_way`: my setup. I had set `GIT_CONFIG_GLOBAL` against that server, and two tests shared one file then. It is not set any more.
- Without root, before the setup was right: `daemon` (`target/tmp` belonged to root) and one test of `ci_import` (no `cargo` for that user). Both pass now.
- Tests of the site under `bun`: the same ones fail on `train-68` here. The container has no WebKit, and the copy they ran in was no git repository.

## Not tried

- macOS and Windows at run time. The code for them went through clippy only.
- What the reports of the reviewers list as open: a FIFO in the place of a manifest makes some commands wait, `rasp i18n split` with keys that differ only in case on Windows and macOS.
- The report of review-67-fixes still says that the review is not finished. Everything they had pushed is in.

`wip-reviewed-70` could not be deleted: the remote refuses that from here with HTTP 403. It points at the last commit of this branch and holds nothing else, so it can be deleted.

## Which commit of each part is in

main 9266c924f, train-68 f3e0a3d1d, review-67-fixes 7e20e47f9, review-69-fixes 23d8d4a6d, review-68-fixes 2f7e3c5a3, land-70 a85c83a0a, review-70-fixes 2e0e52c05.

FIX READY ac5a47c9c2635848eca982862fa1e04c24e1a152
