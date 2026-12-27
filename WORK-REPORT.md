# JR3: the last train before the release

`reviewed-74` holds main 9266c924f, land-63, 65, 70, 71, 72, 73 and 74, and the repairs of the reviewers of these batches.

## State

The finish line is reached apart from the checks named as unfinished below. The branch merges into main 4678f0d3a without a conflict, everything compiles, clippy is clean, and every repair of the reviews is in it. `git diff` between main 4678f0d3a and 3eff85b4d is empty and 3eff85b4d is in this history, so the squashed batch of main is recorded as merged without a change.

## What went on top of level-73 (1d8452de6), in this order

| Part | Commit | Conflicts | How they were decided |
| --- | --- | --- | --- |
| wip-joined, which is level-73 with land-74 | 5d570967a | none | taken as it is |
| wip-land-73 | 92afec8c2 | none | one commit after level-73, only the table of known failures |
| wip-land-72 with wip-land-63 | f04e2c3ab, dbc3b9038 | 26 files | Both sides solved the same things twice. The side of level-73 stays, and what only land-72 has came over: a refused script counts as not checked (exit 2, `tests/deep_files.rs`), `ignoreFiles` of knip is a list, a crash while a declaration file is read names it, the limit of nesting is not one too high |
| wip-land-74 | 8d70f7d00 | 4 | the field that is not there needs no `..`; the comments of an `.eslintrc` were already read right in another way |
| wip-review-72-fixes | 872263d44 | 8 files | see "Where two sides said different things" |
| review-74-fixes | c1a740e2b | 5 files | see below |
| reviewed-71 | f07714d65 of `wip-reviewed-71` | 15 files, 1 for the last part | see below; in `src/deadcode/js/tsconfig.rs` one side names a file that cannot be read and the other stops at deep nesting, both stay |

The reviewers of land-72 and land-74 moved their branches onto newer states several times. `git range-diff` showed the same repairs each time, so the newer states are recorded as merged without a change. The commits in the tables below are the ones that were merged first.

## Where two sides said different things

- `rasp hooks migrate`: the base had written it anew and reads the options of each tool from a table, the reviewer of land-72 had repaired the old one. The new one stays. From the repair came: a path and the list of staged files go into the new command together (`isort src` becomes `rasp lint --fix --select I src {staged_files}`), since before a staged file outside of the path was no longer checked. A husky line with `cd` stays whole, options included, so the folder and the options are kept in another way than on the branch of the reviewer; its test says so now.
- Control characters: the reviewer of land-72 shows all of them, the reviewer of land-74 lets the colors of a tool pass. Failures, which can hold the output of a tool, keep its colors. Names and warnings, which are texts of rasp about the project, never do.
- `rasp i18n extract --check`: reviewed-71 fails for a file that cannot be read, the reviewer of land-74 for a file that does not parse and for a text left for a person. All three count now, `--json` lists them under `skipped` and names them on stderr.
- `rasp audit site`: reviewed-71 ends with an error at a folder that cannot be listed, land-74 names links to pages that are gone. Both stay.
- The JavaScript loader had two functions that find the type of a file whose name is not UTF-8. One is left.
- `src/deadcode/js/named.rs` of reviewed-71 is `named_files.rs` here. Its changes went there.

## Faults of the merge that the tests found, and their fixes

| Fault | Fix |
| --- | --- |
| `rasp lint --lsp` ended with 2 after a script that is nested too deep, because such a script counts as not checked | The server answers with a diagnostic and ends with 0. Only a run on the command line counts files (`the_language_server_names_a_deep_file_and_goes_on`) |
| A warning about a build file let the colors through that the project had put into a name | Warnings show every code (`a_note_about_a_build_shows_its_control_characters`) |
| `a_text_that_is_left_by_hand_is_no_clean_file` took 3000 levels for too deep, which the base can read since it has a larger stack | The test uses 30000 levels |
| `a_config_named_in_the_options_file_replaces_the_config_of_the_folder` looked at stderr. It fails on level-73 too, where `rasp fmt` prints the reason on stdout as here | The test of land-72, which looks at stdout |
| `schema::validate` was three lines longer than clippy allows after two sides added to it | The part that tells of unread files is a function |
| Two new tests of the last commits of reviewed-71 and land-74 broke a clippy rule (`create_dir`, `assertions_on_result_states`) | Written another way, same checks |
| `src/fmt/depth.rs` did not compile without the optional languages: a list of letters that every build uses took its import from a line for JavaScript only | The import has no condition. All 1269 tests of that build pass |
| `a_report_of_pmd_without_files_is_told` and the rows of Checkstyle and PMD in `no_cell_of_the_table_is_falsely_clean` (land-74) stood for a rasp that starts both programs for every file. With land-72 rasp has their rules itself, so nothing was started and nothing could go wrong | Their projects have a rule or an option that rasp does not have, so the official programs run and are tested as before. New row `java/Own.java` in the table for the rules of rasp itself |
| `rasp fmt --check` on this repository found an example in DIVERGENCES.md, and formatting it would have removed what the example shows | The example is marked as text, as the reviewer of land-72 did a minute earlier |

## Repairs of the reviews, all in this branch

### review-72-fixes

| Repair | Commit | Test |
| --- | --- | --- |
| fix(java): a slow PMD pattern no longer hides the findings of later files | a5e8b7e84 | `crates/rasp-java/tests/project_limits.rs`: `a_pattern_of_pmd_that_takes_too_long_is_an_error_and_hides_nothing_later` |
| fix(java): read a line comment with its line end, as PMD does | ba5a7b1ce | `crates/rasp-java/tests/projects/pmd/comment_line_ends/Marks.java`; `crates/rasp-java/tests/projects/pmd/comment_line_ends/Windows.java`; `crates/rasp-java/tests/projects/pmd/comment_line_ends/findings.txt` |
| fix(java): refuse a PMD value in another case, as PMD does | c2b29c992 | `crates/rasp-java/tests/project_limits.rs`: `a_value_of_pmd_in_another_case_is_refused` |
| fix(java): format a file whose /// comment has a <BR> | 06198ff32 | `crates/rasp-java/src/check.rs`: case in `what_the_formatter_does_is_accepted` |
| fix(java): show a text of a Checkstyle file only for the fault it is for | c8760b167 | `crates/rasp-java/tests/project_texts.rs`: `a_text_for_one_fault_of_a_module_is_not_shown_for_another` |
| fix(java): ignore the message of a whole category of PMD, as PMD does | 58c95dbc5 | `crates/rasp-java/tests/project_texts.rs`: `a_message_on_a_whole_category_of_pmd_says_nothing` |
| fix(java): take the first of two values of a PMD property, as PMD does | 6e8c261c6 | `crates/rasp-java/tests/project_texts.rs`: `the_first_of_two_values_of_a_pmd_property_counts` |
| fix(java): refuse a PMD priority with blanks, as PMD does | 8bf9248ef | `crates/rasp-java/tests/project_texts.rs`: `a_priority_of_pmd_with_blanks_is_refused` |
| fix(java): refuse a number in a rules file that Java cannot hold | d1aad012f | `crates/rasp-java/tests/project_texts.rs`: `a_number_that_java_cannot_hold_is_refused` |
| fix(java): an optional suppression file that cannot be read is not a missing one | cf80ef0d8 | `crates/rasp-java/tests/project_texts.rs`: `an_optional_suppression_file_is_ignored_only_when_it_is_missing` |
| fix(java): follow a build file that is not UTF-8 | fced2c3ed | `tests/jvm_odd_build_files.rs`: `a_build_that_is_not_utf8_still_chooses_the_rules` |
| fix: show the control characters that a project puts into a note | 386a7fd22 | `tests/jvm_odd_build_files.rs`: `a_note_about_a_build_shows_its_control_characters` |
| fix(doctor): a Python file named like an option is only a file | 9ca07bbb0 | `tests/doctor_cli.rs`: `a_python_file_named_like_an_option_is_only_a_file` |
| Name the origins of rasp-kotlin and use the plain Apache text | 29069459a | documentation only |
| fix(java): name the place of a comment that formatting would change | 55c6c0e79 | `crates/rasp-java/src/check.rs`: `a_changed_comment_is_named_by_its_place` |
| fix(java): refuse a repetition with reversed bounds, as Java does | 69d32c65d | `crates/rasp-java/tests/project_limits.rs`: `a_repetition_with_reversed_bounds_is_refused` |
| fix(java): check endless loops in each other in a time that does not double with each | 9529187a0 | `crates/rasp-java/tests/project_limits.rs`: `loops_without_an_end_in_each_other_are_checked_at_once` |
| docs: name the places where Java and Kotlin differ from the official tools | 36807fd25 | documentation only |
| fix(java): follow an allowedDistance of 0 | 66f87844e | `crates/rasp-java/tests/projects/checkstyle/no_distance/A.java`; `crates/rasp-java/tests/projects/checkstyle/no_distance/findings.txt`; `crates/rasp-java/tests/projects/checkstyle/no_distance/rules.xml` |
| fix(java): format a file whose /// comment has two open fences | 8d3799ae4 | `crates/rasp-java/src/check.rs`: case in `what_the_formatter_does_is_accepted` |
| fix(java): a variable named sealed is not the keyword | 8ad778e07 | `crates/rasp-java/tests/projects/checkstyle/sealed_as_name/A.java`; `crates/rasp-java/tests/projects/checkstyle/sealed_as_name/S.java`; `crates/rasp-java/tests/projects/checkstyle/sealed_as_name/findings.txt` |
| fix(java): one @throws describes one of two exceptions of a name, as Checkstyle does | 08a2a4c23 | `crates/rasp-java/tests/projects/checkstyle/throws_of_one_name/A.java`; `crates/rasp-java/tests/projects/checkstyle/throws_of_one_name/findings.txt`; `crates/rasp-java/tests/projects/checkstyle/throws_of_one_name/rules.xml` |
| fix(kotlin): format a file with an if that has no first branch | d04701fcf | `crates/rasp-kotlin/src/meaning/tests.rs`: `a_missing_branch_is_an_empty_one` |
| fix(java): an import of all types in a class is not an import of the class | ca9311a18 | `crates/rasp-java/tests/projects/checkstyle/star_import_types/A.java`; `crates/rasp-java/tests/projects/checkstyle/star_import_types/B.java`; `crates/rasp-java/tests/projects/checkstyle/star_import_types/findings.txt` |
| fix(java): leave an indentation of 0 to Checkstyle | b6f05f90d | `crates/rasp-java/tests/project_limits.rs`: `an_indentation_without_width_is_refused` |
| docs(java): name two more layouts where rasp differs | ca016e841 | documentation only |
| fix(watch): follow the files that a Checkstyle, PMD or Gradle config names | a0e43dcf3 | `src/watch/depends.rs`: `a_file_that_a_jvm_config_names_reaches_what_it_governs` |
| fix(hooks): migrate keeps the folder and the options of a command | 78bfc43c9 | `tests/hooks.rs`: `migrate_keeps_the_folder_that_a_husky_line_goes_to` |
| fix(hooks): a staged file named like an option is only a file | 06925fa2f | `tests/hooks.rs`: `a_staged_file_named_like_an_option_is_only_a_file` |
| fix: count a file whose name is not UTF-8 as not checked | 03705900d | `tests/file_names_like_options.rs`; `tests/names_not_utf8.rs` |
| fix(lint): --staged and --changed see the whole repository from a subfolder | ebfb5cdf4 | `tests/scoped_files.rs`: `a_lint_of_staged_files_in_a_subfolder_sees_the_whole_repository` |
| fix(java): read a config that still names a runtime | 4af17dd6d | `tests/config_schema.rs` |
| fix(java): leave Java alone when Spotless formats it with another tool | 228263c10 | `tests/jvm_project_formatter.rs`: `java_is_left_alone_when_a_step_of_spotless_formats_it`; `tests/jvm_project_formatter.rs`: `a_config_that_still_names_a_runtime_is_read` |
| fix(python): refuse code on standard input that is nested too deeply | 5f4ff21f4 | `tests/fmt_nesting.rs`: `python_that_is_too_deep_fails_on_stdin` |
| fix(lint): name the place of an error that --diff finds in Python | c4193117e | `tests/diff_order.rs`: `every_error_of_a_file_that_is_no_python_has_its_place` |
| docs: name how far a prettier-ignore reaches in YAML | b88c68fba | documentation only |
| fix(java): find the libraries of PMD when RASP_PMD names its own program | 38e0e214f | `src/tools/java_inputs.rs`: `the_libraries_of_pmd_are_beside_its_program_or_above_it` |
| docs(java): name four more places where rasp and PMD differ | dfb14be60 | documentation only |
| fix(java): show the start of a comment in a message, without control characters | 4eee04471 | `tests/raw_output.rs`: `names_and_lines_of_a_project_reach_the_terminal_without_control_characters` |
| fix(java): format a file whose /// comment wraps before a > or leaves a fence open above the first class | 273e12717 | `crates/rasp-java/src/check.rs`: case in `what_the_formatter_does_is_accepted` |
| fix(kotlin): keep the body of a function without a type, and change the others | f53694068 | `crates/rasp-kotlin/tests/meaning.rs`: `a_function_without_a_type_keeps_its_body_and_the_others_change` |
| fix(kotlin): remove a blank line between imports below a license | 31e97bc99 | `crates/rasp-kotlin/tests/meaning.rs` |
| fix(java): find the space before an annotated array in GenericWhitespace | 5f7c6aac7 | `crates/rasp-java/tests/projects/checkstyle/annotated_arrays/A.java`; `crates/rasp-java/tests/projects/checkstyle/annotated_arrays/findings.txt`; `crates/rasp-java/tests/projects/checkstyle/annotated_arrays/rules.xml` |
| fix: show the control characters of a project as text in every note and failure | cb374719c | `tests/hostile_project.rs`, `tests/raw_output.rs` |
| fix(fmt): say that a biome config extends itself instead of giving no reason | 556958123 | `tests/hostile_project.rs`: `a_config_that_extends_itself_is_named_with_the_reason` |

### review-74-fixes

| Repair | Commit | Test |
| --- | --- | --- |
| json5: end a comment at every sign that ends a line, before the depth is counted | dd8314113 | `src/deep_json.rs`: `every_sign_that_ends_a_line_ends_a_comment` |
| env: stop when the references of a file multiply each other | 630a9e40d | `tests/env_files.rs`: `references_that_multiply_each_other_do_not_fill_the_memory` |
| env: end a value at its first comment, also behind a tab | f60af3855 | `tests/env_files.rs`: `the_first_comment_behind_a_value_ends_it` |
| i18n: keep the comment behind a YAML value that is filled in | b37d4c5b5 | `tests/i18n_written_files.rs`: `a_comment_behind_a_yaml_value_stays` |
| i18n: write only whole tags into Android strings, with valid addresses | d0f5686fb | `tests/i18n_written_files.rs`: `an_android_string_stays_valid_xml` |
| schema: find nothing in a YAML file without any text, as before | 74e73585f | `tests/schema_verdicts.rs`: `a_yaml_file_without_any_text_has_nothing_to_check` |
| css: name an unclosed bracket also when comments or texts hold brackets | 506344dda | `tests/fmt_growth.rs`: `a_bracket_that_only_a_comment_or_a_text_closes_is_named_at_once` |
| migrate: show control characters of the project instead of sending them | 32316d0c4 | `tests/config_migrate.rs`: `the_codes_of_a_project_for_the_terminal_are_shown_and_not_sent`; `tests/config_migrate.rs`: `the_name_of_an_unread_config_sends_no_code_to_the_terminal` |
| init: name a branch so that YAML and GitHub read it as it is | 202293db5 | `tests/pipelines.rs`: `init_names_a_branch_with_signs_that_github_and_yaml_read` |
| i18n: fail extract --check when a text is left for a person or a file was not read | 2d4e09a68 | `tests/i18n_kept_files.rs`: `a_text_that_is_left_by_hand_is_no_clean_file` |
| i18n: show control characters of texts and keys instead of sending them | 110b20130 | `tests/i18n_kept_files.rs`: `the_codes_of_a_text_for_the_terminal_are_shown_and_not_sent` |
| write: remove the folder of a run that was killed before it had a lock | befa78c0f | `tests/killed_runs.rs`: `a_run_killed_before_its_folder_had_a_lock_leaves_nothing_after_the_next_run` |
| Show control characters of tasks, hooks and Python paths instead of sending them | 63eaaf4ff | `src/style.rs`: `only_the_colors_of_a_tool_pass` |
| Leave the Polish and German texts of a test out of the spelling check | d8524cb1e | `typos` |
| site: format the page about i18n | 3b2f3f669 | `rasp fmt --check` on this repository |
| Show control characters of files that were not checked, and of failures, instead of sending them | 1e030cdf4 | `tests/hostile_project.rs` |
| i18n: read a PO line with any blanks between its keyword and its text | a5e7fd52b | `tests/i18n_kept_files.rs`: `a_po_catalog_may_hold_any_blanks_between_a_keyword_and_its_text` |
| Show control characters of files without a linter, of notes and of formats of errors | d1b18b4c0 | `tests/hostile_project.rs` |
| deadcode: read the tsconfig files that others extend with the limit for deep nesting | e99e0aebc | `tests/deadcode_nesting.rs`: `a_deep_tsconfig_that_another_one_extends_ends_no_run`, new here. It passes on level-73 too, which reports the same file in another place |
| Leave the planted spelling mistakes of the table of faults out of the spelling check | 82c7145db | `typos` |
| Test that the notes of a command send nothing to the terminal | c17e6bdce | `tests/hostile_project.rs`: `the_notes_of_a_command_send_nothing_to_the_terminal` |
| Read every tsconfig with the limit for deep nesting, and end no comment at its own star (land-74) | 3a2edfc89 | `src/deep_json.rs`: `a_comment_does_not_end_with_its_own_star`; `tests/config_migrate.rs`: `a_comment_of_an_eslintrc_does_not_end_with_its_own_star` |

### review-71-fixes

| Repair | Commit | Test |
| --- | --- | --- |
| Keep a trait whose methods only conditional code calls | cb3b85993 | `a_rust_fix_keeps_a_trait_whose_methods_only_conditional_code_calls` in `tests/rust_unchecked.rs`; `a_trait_serves_code_that_calls_a_method_and_never_names_it` in `src/tools/rust/conditional.rs` |
| Keep an import that only a file for another system reaches | e0e89a51f | `a_rust_fix_keeps_an_import_that_a_file_for_another_system_reaches` in `tests/rust_unchecked.rs`; `a_file_reaches_an_import_only_through_a_module_above_it` in `src/tools/rust/conditional.rs` |
| Do not wait for a pipe beside the files of a step | cb2db088b, in `level-71` already | `a_step_in_a_folder_waits_for_no_pipe_beside_it` in `tests/pipeline_around.rs` |
| Report the same as rubocop-rspec for four kinds of descriptions and arguments | 8bc7bc628 | cases in `crates/rasp-ruby/tests/rspec.txt` |
| Keep the code where a correction of rubocop-rspec changes what a test checks | 50459d603 | cases in `crates/rasp-ruby/tests/keep_code.txt` and `keep_code_corrected.txt` |
| Keep the code where a correction of rubocop-sorbet does not run | 7d234aa99 | cases in the same two files |
| End the reading of a deep signature in a comment and of a block in a block | 08842e76a | `a_type_without_an_end_or_with_a_block_in_a_block_is_no_signature`, `a_block_of_an_asserted_value_stays_with_its_call`, `a_signature_stays_in_its_branch` in `crates/rasp-ruby/tests/sorbet_safety.rs` |
| Leave out a correction that changes the text of a heredoc | 11baaff6b, 4e7b916f8, fef3d4f17 | cases in `keep_code.txt` and `keep_code_corrected.txt` |
| See the names that a regular expression sets as local variables | beb06e05a, 6b25d6256 | cases in the same two files |
| Find the here-documents of a line without going through those of the file | 1f66060e9 | none of its own: the result is the same, only the time differs |
| Match a text against a regular expression in the generated Ruby programs | 65644d222 | `scripts/ruby-behavior.py` itself |
| Read a script with lone carriage returns as lines | 1af6ba812a12760a842622fde9f01e6c7f205c90 | `lines_that_end_with_a_carriage_return_add_no_text_to_a_page` in `src/fmt/tests.rs` |
| Say which corrections of a heredoc are left out, and that the first generated programs held no match | 17eacce1f, 025c63b6f | documentation only |

### review-65-fixes

| Repair | Commit | Test |
| --- | --- | --- |
| Leave C and Swift files alone while their ignore list cannot be read | b0f9e2784 | two more cases in `tests/unreadable_configs.rs` |
| Change no file while an ignore file that may list it cannot be read | 88941f0eb | `a_file_is_not_changed_while_a_list_that_may_name_it_cannot_be_read` in `tests/unreadable_configs.rs` |
| Merge translations below an ignore file with a line that is no pattern | 16a1ed6cb | `translations_are_merged_below_a_list_with_a_line_that_is_no_pattern` in `tests/honest_files.rs` |
| Find how many threads fit without trying every number | 88294eea3 | `fewer_threads_start_where_not_all_of_them_fit` in `crates/rasp-write/src/address_space.rs`, with a limit of `usize::MAX` threads |
| Leave SQL files alone while a list that may name them cannot be read | 9be330f9f | `a_query_is_not_changed_while_a_list_that_may_name_it_cannot_be_read`, `nothing_is_changed_while_the_config_of_git_cannot_be_read` in `tests/unreadable_configs.rs` |
| Promise no change from the cache while a list cannot be read | 76178732e | `a_kept_result_does_not_promise_a_change_while_a_list_cannot_be_read` in `tests/unreadable_configs.rs` |
| Test refused threads with the same answers in CI and in GitHub Actions | 45aeaab3c, 40010c5e3 | `tests/refused_threads.rs` |
| Open no file outside of the project that a proto file imports | 2396ab14c | `an_import_that_leaves_its_root_is_not_opened` in `tests/proto_import_roots.rs` |
| Ask nobody to open a workflow outside of the project | d37cf5140 | `a_workflow_outside_of_the_project_is_not_asked_to_be_readable` in `tests/unreadable_configs.rs` |
| Name no unreadable config that a nearer one replaces | 2ff757843 | `a_closed_config_behind_a_nearer_one_changes_nothing` in `tests/unreadable_configs.rs` |
| Let cargo test end after the test of the MDX thread | 3ba8eea20fac940515a0ae5566cfa5fd5e76e3f3 | `a_file_that_crashes_the_mdx_parser_is_left_alone` keeps what the removed line checked |
| Keep the answers for Python files of the run that makes the cache folder | aa26be767 | `a_folder_of_our_own_right_before_the_first_look_is_no_change` in `crates/rasp-write/src/own.rs` |

### reviewed-71, after its report

| Repair | Commit | Test |
| --- | --- | --- |
| Name the output folder that cannot be listed, and test what a step may not keep | 51f9907ae | in `tests/pipeline_inputs.rs` |
| Test that a closed folder of workflows is named | cd5d47453 | itself, in `tests/ci_import.rs` |
| Name no closed folder that a static audit leaves out | a916d430c | `a_page_or_a_folder_that_cannot_be_read_is_named` in `tests/audit.rs`, for a user that is not root |
| Name a `tsconfig.json` that another one extends and that cannot be read | f07714d65 | two more cases, `base.json` and `.github/actions/a/action.yml`, in `tests/unreadable_configs.rs` |
| No fix of PHP needs a newer PHP while `composer.json` cannot be read | f07714d65 | `no_fix_needs_a_newer_php_while_the_manifest_cannot_be_read` in `tests/php_fix_keeps_meaning.rs` |

## Test names

12880 tests. None of level-73, land-72 or its reviewer is missing, apart from the first one below. The other sides hold 42 names more, which land-72 removed together with what they tested (769de22ea), so level-73 does not hold them either. Most are about starting google-java-format and ktlint. Those in `src/diagnostic.rs`, `src/fmt/tests.rs` and `src/fmt/yaml_quotes.rs` test functions that are gone. What they stood for was tried on the program: a YAML text in quotes over several lines that starts at the margin is still repaired, and the number of changed lines is still shown.

- `a_named_python_file_stays_as_it_is_when_no_thread_can_look_for_it` is now `a_named_python_file_is_formatted_when_no_thread_can_look_for_it`, which asks for more
- `src/diagnostic.rs`: `positions_in_any_order_equal_single_positions`
- `src/fmt/editorconfig.rs`: `only_sections_that_every_reader_matches_alike_are_trusted`
- `src/fmt/tests.rs`: `diff_summary_counts_lines`, `the_diff_summary_of_a_short_text_counts_what_the_whole_diff_shows`
- `src/fmt/yaml_quotes.rs`: `only_lines_left_of_the_quote_move`
- `src/tools/java.rs`: `a_long_path_does_not_push_the_reason_out`, `a_quoted_stdin_is_not_the_name_of_the_file`, `batch_errors_are_attributed_to_their_files`, `defaults_keep_every_google_java_format_pass_on`
- `src/tools/kotlin.rs`: `files_are_split_over_the_runs_that_fit_at_once`
- `src/tools/kotlin_tokens.rs`: `a_call_a_loop_without_a_body_and_text_are_left_alone`, `a_string_with_more_dollars_keeps_a_lone_brace_as_text`, `an_accessor_after_a_semicolon_is_found`, `code_after_text_is_still_read`, `odd_text_is_read_to_its_end`
- `src/tools/mirror.rs`: `batches_split_by_argument_bytes_and_keep_every_path`
- `src/tools/tool_key.rs`: `inherited_files_that_cannot_be_named_turn_the_cache_off`
- `tests/child_limits.rs`: `a_batched_java_format_past_the_time_limit_fails_its_files`
- `tests/fmt_nesting.rs`: `formatting_stops_with_an_error_when_large_stacks_cannot_be_allocated`
- `tests/fmt_stuck_file.rs`: `a_large_file_is_formatted_in_a_run_of_its_own`
- `tests/format_parity.rs`: `java_follows_the_google_java_format_style_of_the_build`, `java_in_many_batches_matches_google_java_format_file_by_file`, `java_matches_google_java_format`
- `tests/honest_files.rs`: `a_language_without_its_runtime_is_named_and_fails_the_check`
- `tests/java_lint_parity.rs`: `jvm_format_matches_the_native_build`, `lint_matches_checkstyle`, `lint_matches_pmd`, `lint_over_many_chunks_matches_one_checkstyle_run`
- `tests/journeys/coverage.rs`: `shell_and_java_formatter_settings_reach_shfmt_and_google_java_format`
- `tests/kotlin_fix_broken_output.rs`: `a_fix_that_ktlint_cannot_read_again_is_not_written`
- `tests/kotlin_parity.rs`: `fmt_check_formats_kotlin_in_one_batch_without_writing`, `jvm_log_lines_on_stdout_leave_lint_and_fmt_intact`
- `tests/ktlint_internal_error.rs`: `an_error_inside_a_ktlint_rule_is_told_without_its_stack_trace`, `java_never_leaves_out_why_a_rule_failed`
- `tests/ktlint_order.rs`: `ktlint_is_given_the_largest_files_first`
- `tests/lint_ktlint_batches.rs`: `a_collector_the_user_chose_is_kept`, `kotlin_files_are_shared_out_and_every_one_is_reported`
- `tests/missing_tools.rs`: `an_editorconfig_that_cannot_be_read_turns_nothing_off`, `google_java_format_on_the_jvm_names_java`
- `tests/support/falsely_clean/faults.rs`: `google_java_format_that_prints_something_is_told`, `ktlint_that_fails_with_an_empty_report_is_told`
- `tests/whole_files.rs`: `ktlint_leaves_the_old_or_the_new_text`

## Checks

| Check | Result |
| --- | --- |
| `cargo clippy` for the workspace and for the vendored crates, as in ci.yml, on the last commit | clean |
| `cargo fmt --all --check`, `typos`, `rasp --deny-warnings` and `rasp fmt --check` on this repository, on the last commit | clean |
| `scripts/clippy-elsewhere.py` for Windows and macOS | clean, before the last merges |
| Whole workspace with CI=true, GITHUB_ACTIONS=true and the parity tools | Run in two parts. The first ended after 6468 tests at the limit of 60 minutes that `.config/nextest.toml` sets for one run: 6460 passed, 3 failed, 5 were stopped by that limit. The second had all tests that were left and the areas of the last changes: 4899 tests, 4897 passed, 2 failed. All that failed are in the table below, are repaired and pass now. The first part ran on an earlier state of the merge and once more on 00e194e9d, see below |
| `cargo nextest run --locked --no-default-features --bin rasp` | 1269 passed |
| Tests of the CSS and the Markdown parser as in ci.yml | 8 and 74 passed |
| `eval` and `scripts` tests in Python, `licenses.py --check`, `check-version.sh` | pass |
| Build of the site with the data of this build | complete, 262 pages |
| Names of the tests of all sides | none is missing, apart from the ones named above |
| `scripts/bench.py count --limit 3` with GITHUB_ACTIONS=true, against level-73 and against main | passes, table below |

Unfinished, since `reviewed-75` took the work over: the second run of the first part, on 00e194e9d, was stopped after 6282 of 6304 tests had passed (none failed, 4 were cut off and 18 never started, in `sql_crash`, `sql_covers` and `sql_dialects` or after them); `fuzz_fmt`, the doc tests, the tests as a user that is not root and a new instruction count on the last commit were not run (the numbers below are from a build before the last merges); and `wip-reviewed-74` holds one repair that is not in this branch, 200167a49, which brings dbd95126e of land-74 (search for named files with one thread when not all can start) to `src/deadcode/js/named_files.rs`. It is formatted, but was never compiled or tested.

## Every test that failed

| Test | Why |
| --- | --- |
| the four tests of the first run, in "Faults of the merge" above | faults of the merge or tests of one side that expected what the other side changed |
| `a_report_of_pmd_without_files_is_told`, `no_cell_of_the_table_is_falsely_clean` | they started official Java linters that rasp no longer needs; see above. The new row for Java failed once more because it had taken the config of the folder above |
| `a_temporary_folder_that_cannot_be_used_stops_nothing` | its stand-in was google-java-format, which rasp no longer starts. It uses `shfmt` now, and the official Checkstyle at the place where rasp writes a file to the temporary folder for it |
| `the_installed_programs_name_the_same_options` | the `dnf` of this machine is broken (it is made for Python 3.12 and the machine has 3.13). With a wrapper that starts it with 3.12 the test passes |
| `odd_files_are_read_without_a_crash` and four more of `sql_dialects` | stopped by the limit of 60 minutes, not failed. They pass in the second part |

## Instructions before and after

| Command | level-73 | this branch | against level-73 | against main 9266c924f |
| --- | --: | --: | --: | --: |
| start | 2155073 | 2154130 | -0.0% | +0.0% |
| check cold | 38820813 | 38814954 | -0.0% | -0.4% |
| check warm | 19834896 | 19837180 | +0.0% | +0.9% |
| fmt cold | 356160342 | 356305799 | +0.0% | -1.1% |
| fmt warm | 28695640 | 28499462 | -0.7% | -12.9% |
| fmt rust | 34750781 | 34265177 | -1.4% | +2.2% |
| lint cold | 175341107 | 175500646 | +0.1% | +0.0% |
| lint warm | 59622245 | 60507637 | +1.5% | +0.9% |
| spell cold | 309677311 | 311203999 | +0.5% | +0.6% |
| spell warm | 209254512 | 210697991 | +0.7% | +0.8% |
| grep | 12157865 | 12151693 | -0.1% | +0.0% |
| files | 14420891 | 14450084 | +0.2% | +0.7% |
| loc | 22523978 | 22526906 | +0.0% | +1.2% |
| lint | 154853886 | 155290440 | +0.3% | +0.2% |
| lint one | 4462279 | 4466848 | +0.1% | +2.4% |
| long line | 185039294 | 185183251 | +0.1% | -2.1% |
| python lint cold | 579692149 | 579823238 | +0.0% | -2.7% |
| python lint warm | 41756258 | 41758171 | +0.0% | +0.2% |
| python fmt cold | 699562168 | 700636980 | +0.2% | -0.8% |
| python fmt warm | 15634854 | 15823463 | +1.2% | +1.7% |
| deadcode js | 122593389 | 100607108 | -17.9% | -9.1% |
| deadcode python | 111312763 | 25215287 | -77.3% | -77.5% |
| audit web | 16031132 | 16036886 | +0.0% | +0.2% |
| i18n check | 91709038 | 90780914 | -1.0% | -2.0% |
| schema check | 30279796 | 27552853 | -9.0% | -12.2% |
| run warm | 41803790 | 41901676 | +0.2% | -8.5% |
| plan | 41687861 | 41767976 | +0.2% | -8.6% |
| ci import | 58594777 | 58757754 | +0.3% | +0.4% |
| doctor | 50138337 | 50323307 | +0.4% | +1.5% |
| watch | 372608223 | 266462486 | -28.5% | -25.4% |
| binary bytes | 176946056 | 178889912 | +1.1% | +8.9% |

Above 1% against level-73:

- lint warm, +1.5%: counted function by function, two runs differ by 0.1 to 0.3% only, and the rest changes from run to run.
- python fmt warm, +1.2%: every line of the output is looked through for control characters, about three instructions for each byte. This is one of the repairs.
- size of the program, +1.1%.

FIX READY 00e194e9dc6626eb5b3500fc439423720c63ac26
