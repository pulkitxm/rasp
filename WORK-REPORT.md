# The train after train-70: land-65 and land-71 with the repairs of their reviewers (JR2)

Not finished: the checks below that are marked as open still run.

## What is in

| Part | Commit | How |
| --- | --- | --- |
| `train-70` | 5a71b6a7d | the base, on `main` 9266c924f |
| `level-71` | 01b1f63ff | merged; holds land-65, land-70 and land-71 as the session joined put them together |
| `wip-land-65` | 02cf89da0 | merged; `land-65` does not exist |
| `review-71-fixes` | 223300c07 of `wip-review-71-fixes` | merged; the last commit is only its report |
| `review-65-fixes` | aa26be767 | merged |

`train-70` is one commit on `main`, so git knew nothing of the commits of land-70 that `level-71` holds as well. For the merge the files of `wip-reviewed-70` (the same files, with their history) were given to git as the origin of `train-70`, only in this clone. That made 15 files with conflicts out of 34. The history that is pushed is not changed.

## Repairs of the reviews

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
| See the names that a regular expression sets as local variables | beb06e05a | cases in the same two files |
| Find the here-documents of a line without going through those of the file | 1f66060e9 | none of its own: the result is the same, only the time differs |
| Match a text against a regular expression in the generated Ruby programs | 65644d222 | `scripts/ruby-behavior.py` itself |
| Read a script with lone carriage returns as lines | 1af6ba812a12760a842622fde9f01e6c7f205c90 | `lines_that_end_with_a_carriage_return_add_no_text_to_a_page` in `src/fmt/tests.rs` |
| Say which corrections of a heredoc are left out | 17eacce1f | documentation only |

### review-65-fixes

| Repair | Commit | Test |
| --- | --- | --- |
| Leave C and Swift files alone while their ignore list cannot be read | b0f9e2784 | two more cases in `tests/unreadable_configs.rs` |
| Change no file while an ignore file that may list it cannot be read | 88941f0eb | `a_file_is_not_changed_while_a_list_that_may_name_it_cannot_be_read` in `tests/unreadable_configs.rs` |
| Merge translations below an ignore file with a line that is no pattern | 16a1ed6cb | `translations_are_merged_below_a_list_with_a_line_that_is_no_pattern` in `tests/honest_files.rs` |
| Find how many threads fit without trying every number | 88294eea3 | see "Without a test" |
| Leave SQL files alone while a list that may name them cannot be read | 9be330f9f | `a_query_is_not_changed_while_a_list_that_may_name_it_cannot_be_read`, `nothing_is_changed_while_the_config_of_git_cannot_be_read` in `tests/unreadable_configs.rs` |
| Promise no change from the cache while a list cannot be read | 76178732e | `a_kept_result_does_not_promise_a_change_while_a_list_cannot_be_read` in `tests/unreadable_configs.rs` |
| Test refused threads with the same answers in CI and in GitHub Actions | 45aeaab3c, 40010c5e3 | `tests/refused_threads.rs` |
| Open no file outside of the project that a proto file imports | 2396ab14c | `an_import_that_leaves_its_root_is_not_opened` in `tests/proto_import_roots.rs` |
| Ask nobody to open a workflow outside of the project | d37cf5140 | `a_workflow_outside_of_the_project_is_not_asked_to_be_readable` in `tests/unreadable_configs.rs` |
| Name no unreadable config that a nearer one replaces | 2ff757843 | `a_closed_config_behind_a_nearer_one_changes_nothing` in `tests/unreadable_configs.rs` |
| Let cargo test end after the test of the MDX thread | 3ba8eea20fac940515a0ae5566cfa5fd5e76e3f3 | `a_file_that_crashes_the_mdx_parser_is_left_alone` keeps what the removed line checked |
| Keep the answers for Python files of the run that makes the cache folder | aa26be767 | `a_folder_of_our_own_right_before_the_first_look_is_no_change` in `crates/rasp-write/src/own.rs` |

### wip-land-65 beyond level-71

| Change | Commit | Test |
| --- | --- | --- |
| Watch files behind links, above packages and around steps while a task runs | 211a944d5, in `level-71` already | four tests in `tests/cache_honest/pipelines.rs` and `tests/ci_import.rs` |
| End a thread before its handle goes when its answer has come | 1482d3f39, in `level-71` already | `an_answer_comes_once_its_thread_has_ended` in `src/fmt/mdx.rs` |
| Tell the memory tests where the temporary folder is | b969f8c6e, in `level-71` already | `tests/whole_run_memory.rs` |
| The reads of `src/ci/import`, `src/hooks/install.rs`, `src/tools/golang.rs` and `src/tools/rubocop/code.rs` that wait for a free file and name what cannot be read | in the merge c31b35771, **not** in `level-71` | see "Faults that the merges brought" |

## Checks

Passed on 71e8ce068: `cargo check` and both clippy commands of ci.yml, `cargo fmt --all --check`, typos, the 1738 tests of the files with conflicts and their areas. The whole workspace, the build without the optional languages, clippy for Windows and macOS, the site, rasp on this repository and the instruction count still run.
