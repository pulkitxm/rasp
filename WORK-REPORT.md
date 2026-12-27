# The train after train-70: land-65 and land-71 with the repairs of their reviewers (JR2)

Not finished: the checks below that are marked as open still run.

## What is in

| Part | Commit | How |
| --- | --- | --- |
| `train-70` | 5a71b6a7d, 3eff85b4d | the base; merged again when it moved |
| `main` | 4678f0d3a | `train-70` landed as #1051 with exactly the files of 3eff85b4d, so `main` is merged without a change of any file |
| `level-71` | 01b1f63ff | merged; holds land-65, land-70 and land-71 as the session joined put them together |
| `wip-land-65` | 8cf91cc83 | merged; `land-65` does not exist |
| `review-71-fixes` | 6b25d6256 | merged; `wip-review-71-fixes` 3aee174cf has only its report beyond that |
| `review-65-fixes` | aa26be767, 0cd801c6e | merged; the second is the same line of commits, rebased by the reviewer on the newer `wip-land-65`, and brought no change |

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

### wip-land-65 beyond level-71

| Change | Commit | Test |
| --- | --- | --- |
| Watch files behind links, above packages and around steps while a task runs | 211a944d5, in `level-71` already | four tests in `tests/cache_honest/pipelines.rs` and `tests/ci_import.rs` |
| End a thread before its handle goes when its answer has come | 1482d3f39, in `level-71` already | `an_answer_comes_once_its_thread_has_ended` in `src/fmt/mdx.rs` |
| Tell the memory tests where the temporary folder is | b969f8c6e, in `level-71` already | `tests/whole_run_memory.rs` |
| Write no newer PHP while the manifest of the project cannot be read | fc943bf4e | `no_fix_needs_a_newer_php_while_the_manifest_cannot_be_read` in `tests/php_fix_keeps_meaning.rs`; the code was here already, in the same words |
| Name a `tsconfig` that another one extends and that cannot be read | fc943bf4e | the cases `base.json` and `.github/actions/a/action.yml` in `tests/unreadable_configs.rs` |
| The reads of `src/ci/import`, `src/hooks/install.rs`, `src/tools/golang.rs` and `src/tools/rubocop/code.rs` that wait for a free file and name what cannot be read | in the merge c31b35771, **not** in `level-71` | see "Faults that the merges brought" |

## Conflicts, and how both sides stay in force

- `src/pipeline/step.rs`: `configs` lists every `rasp.toml` and `.raspignore` that a step follows (train-70) and goes through the walk that says when a folder is refused (level-71). It belongs to `files_beside` now, for steps with and without `inputs`, so these files are part of the key **and** are watched while the step runs. level-71 alone knew them only for a step with `inputs`, train-70 alone did not watch them.
- `src/pipeline/cache.rs`: the walk of level-71, with the names in brackets of train-70 (`with_brackets`, `has_the_name`). The struct `Reads`, which decides what is watched, reads the same patterns, so a file such as `app/[id]/page.tsx` is watched as well.
- `src/pipeline/mod.rs`: level-71. What train-70 changed there had moved to `step.rs`.
- `src/audit/static_audit.rs`: the walk of level-71, and each folder that cannot be listed ends the audit with its name (train-70). A walk that the system refuses, for want of threads or open files, ends it too, also when the error names no place.
- `src/schema/mod.rs`, `src/skipped.rs`: `walked_but` is new. It walks as `walked` does and leaves out the errors of places that the caller excludes, which is what train-70 wants for the files that `schema` leaves out.
- `src/env/mod.rs`, `src/deadcode/mod.rs`, `src/deadcode/js/mod.rs`: the texts of train-70 (`style::visible`, the note about unread files, a template known by a whole word), in the walks and outputs of level-71.
- `src/hooks/run.rs`: the second refusal of an unknown hook stays out, as in train-70; it could never run.
- `src/rules.rs`: both sides had accepted the id `ktlint/`, each with its own constant. One is left.
- `crates/rasp-write/src/workers.rs`: the number of threads that fit (level-71), and the large stacks only where four times their space is free (train-70).
- `src/tools/shell.rs`, `tests/audit_fix.rs`, `tests/fmt_php.rs`, `tests/pipeline_around.rs`: both sides.
- `site/src/pages/docs/pipelines.astro`: the text of train-70, which names `.raspignore` as well.
- With `wip-land-65`: the join in `level-71` is kept in `src/cli.rs`, `src/ci/mod.rs`, `src/tools/rubocop.rs`, `src/workspaces`, `crates/rasp-oxc-linter/src/service/runtime.rs` and `tests/watch/main.rs`; both sides do the same there. `REPORT.md` is the file of `main`, byte for byte.

## Where two sides disagreed

- `src/workspaces` and the env files of a step: `wip-land-65` names a closed folder (`own_folder`), `level-71` passes over it (`folder_if_allowed`). `level-71` stays, because it is what `main` does: a package folder that is closed to the user stops no command.
- `a_named_python_file_stays_as_it_is_when_no_thread_can_look_for_it` is the only test name of all sides that is not here. land-65 made rasp format such a file after all, and its test is now `a_named_python_file_is_formatted_when_no_thread_can_look_for_it`, which asks for more.

## Faults that the merges brought or showed, and their repair

- `level-71` had lost what the merge commit c31b35771 of `wip-land-65` changed itself: reads in `src/ci/import` (6 files), `src/hooks/install.rs`, `src/tools/golang.rs` and `src/tools/rubocop/code.rs` that wait for a free file and name what cannot be read. All of it is in now (c5a973d6f). With it `rasp ci import` names a folder of workflows that it cannot list; without it the project looked as if it had no workflows. New test: `a_folder_of_workflows_that_cannot_be_listed_is_named` in `tests/ci_import.rs`.
- From the same commit: an input of a task in a closed folder was passed over, so the task stayed cached whatever happened to that file; and an output folder that cannot be listed was kept as if it held nothing. Both are named now and nothing is kept. They had no test. New: `an_input_in_a_closed_folder_is_named_and_nothing_is_kept` and `an_output_folder_that_cannot_be_listed_is_named_and_nothing_is_kept` in `tests/pipeline_inputs.rs`.
- `src/deadcode/js/named.rs` of train-70 read files with `std::fs::read`, which fails at once when no file is free; it uses `rasp_write::read` now, as every other place of level-71.
- `tests/honest_options.rs` merged without a conflict and did not compile: git had written half a conflict into it. It is the file of train-70, which holds all that level-71 has.
- `rasp audit web --static-only` ended with 2 when a folder that `[audit.web.static] exclude` leaves out was closed. The audit itself (train-70) passes over it, but the search for pages (land-65) named it. It names it no more; an audit in the browser, which visits those pages, still does. The test was there, `a_page_or_a_folder_that_cannot_be_read_is_named` in `tests/audit.rs`, and it says something only for a user that is not root.
- `src/agents/mcp_server.rs` merged without a conflict and held one line twice.

## Checks

The last run of the whole workspace still goes on.
