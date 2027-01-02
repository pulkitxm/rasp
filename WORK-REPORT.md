# read-the-new-base (WK4)

Verdict: **8274f3c7 alone is not ready to merge; with the repairs on this branch it is, as far as this reading goes.** `rasp fmt` loses no code: about 115,000 files and mutants kept every word and comment. These must be in before the merge of #1095, and all of them are repaired here, one commit each:

- `rasp run --config FILE` and `rasp ci --config FILE` started every built-in step without the file, so a project that the file refuses was green, also from the cache. **e18b69972**, with the test of all steps in **14bd85dcf**. Old, also in 0.1.10.
- `--config FILE` without a `[sql] dialect` broke every SQL file ("sqruff crashed"). **5ad8d36f6** and the schema in **646381683**. New in the base: 0.1.10 reads these files, tried again with both programs.
- `--affected` left out the packages that need a deleted or renamed package or folder, and those that reach the changed file through a symbolic link, so the check of a pull request was green with a broken package. **126b8a391**, **c2d86dabe**. Old.
- Within one `rasp run`, a step that makes a folder or a config which a dependency reads was followed by a wrong "cached". **736447e0c**.
- `rasp lint --fix` wrote a real `</style>` into a page, and `const` for a name that a handler or another script changes. **67273fc04**, **b010b43fd**.
- `rasp config migrate` and `rasp hooks migrate` deleted settings of Black, isort, Flake8 and merged YAML keys without a word. **42c04b6d0**, **027e053c5**.
- `deny_warnings` of a package did not count in four output formats, so CI stayed green. **89e87f8f8**.
- `exclude = ["./*.js"]` under `[fmt]` left nothing out, so excluded files were rewritten. **9a99bf8c5**.
- A new step of the TypeScript formatter needed time that grows with the square of the file. **e378b8f0a**.
- A stored result was written through a symbolic link over the files that it leads to, source files too. **9eb7898d6**, from 0.1.11, which needs a correction itself: see (00).
- A task of a folder that git ignores was never cached when a package that names the folder came first. The wrong "cached" that the note about the shared memory fears is not in the base; both cases are tests now. **850c78515**.
- A `spell` step with a `cwd` stayed cached although a file that it reads had changed. **125bde761**, which also replaces the first way of this branch to give the named file to the steps.
- The clippy job and one test were red. **d663fea0f**, **4550e2d3d**.

Base: 8274f3c7 (`settings-with-all-reviews`), 154 commits on 5a9b02bf9. Five independent readers, one for each area of the order, each with the built program; I read every commit that they made.

**`check-the-new-base` (WK3) is joined in d76e6652c**, as a note on this branch asked: its state 55be3964 with every repair of that branch. Both branches had changed `src/workspaces/far/`, `partial_loader/`, two pages and one test file; both effects stay, with the tests of both sides. Another reader than the one who joined them read the result.

**The state for #1095 is the commit in the last line.** It holds no notes and no report. The note asked for it as a branch `base-of-0-2-0`; this session may push only the branches of its order, so that branch is not made: `git push origin <commit>:refs/heads/base-of-0-2-0` makes it.

## Checks

The whole suite runs now.

## Repaired

One commit each, oldest first. Each test fails without its repair.

| commit | what | new test |
| --- | --- | --- |
| 396650f56 | Refuse a file type glob with a folder before braces | - |
| e378b8f0a | Format a file with many comments about constructors in the time it needs | - |
| 9a99bf8c5 | Read ./ in the exclude of every [fmt] table as the folder of its file | `an_exclude_with_a_dot_holds_for_the_folder_of_its_table` in tests/fmt_own_table.rs, `a_line_that_prettierignore_never_matches_is_not_moved` in tests/fmt_own_table.rs |
| bb797b52d | Count the text in the editor for the max_size of a Python file | `max_size_counts_the_text_in_the_editor` in tests/lsp.rs |
| f729932a5 | Name the new places where the formatters print something else on purpose | - |
| 42c04b6d0 | Keep a Black, isort or Flake8 config that rasp.toml would overrule | `a_setting_for_ruff_that_rasp_toml_beats_keeps_its_old_config` in tests/config_migrate.rs, `a_setting_for_ruff_that_rasp_toml_has_too_is_imported` in tests/config_migrate.rs |
| 027e053c5 | Read keys that are merged into a hook of pre-commit or lefthook | `keys_that_are_merged_into_a_hook_of_pre_commit_or_lefthook_count` in tests/hooks_migrate_meaning.rs |
| 84d9fabab | Leave out only the file at the top for `exclude = ./setup.py` of Flake8 | `a_file_at_the_top_that_flake8_leaves_out_hides_no_other_of_that_name` in tests/config_migrate.rs |
| 5f32bd50d | Keep the mode of a config that a move puts back | `a_config_that_is_put_back_after_its_proof_keeps_its_mode` in tests/config_migrate.rs |
| dcf432676 | Name the lines of .eslintignore that take a file back from ignorePatterns | `an_eslintignore_that_takes_a_file_back_keeps_the_config` in tests/config_migrate.rs |
| 89e87f8f8 | Let a package deny its warnings in every output format | `a_package_denies_its_warnings_in_every_output_format` in tests/lint_deny_warnings.rs |
| fe9ae6638 | Read a config of ruff in each spelling of -c | `a_config_of_ruff_counts_in_each_spelling_of_the_flag` in tests/named_config.rs |
| d663fea0f | Let clippy pass with Rust 1.100.1 | - |
| 5ad8d36f6 | SQL files are read again when --config names a file without a dialect | `a_named_rasp_file_without_a_dialect_leaves_sql_files_readable` in tests/named_config.rs |
| e18b69972 | The steps of rasp run --config FILE read that file too | `builtin_steps_read_the_config_that_the_run_names` in tests/pipelines.rs |
| 7e79f7dcc | A lint report names a Python file that is not UTF-8 and is not complete | `a_report_with_a_python_file_that_is_not_utf8_is_not_complete` in tests/lint_not_utf8.rs |
| a6e32c13e | A missing JavaScript file is refused with exit code 2 in every format | `a_missing_script_is_refused_as_any_other_missing_path_is` in tests/lint_explicit_paths.rs |
| 453ecf089 | A quiet lint run that fails for too many warnings counts them | `a_quiet_run_that_fails_for_too_many_warnings_counts_them` in tests/lint_deny_warnings.rs |
| b1ddb97a3 | Findings outside of the folder of the named config have paths that exist | `a_named_file_in_another_folder_keeps_the_places_of_all_findings` in tests/named_config.rs |
| d0274b2ae | A rule of ruff or oxlint under [rules] is told which table it belongs in | `a_rule_of_another_table_is_told_where_it_belongs` in tests/config_wrong_values.rs |
| df01592c8 | The help of --config says that it takes a file with settings of rasp | `help_says_that_config_takes_a_file_with_settings_of_rasp` in tests/lint_help.rs |
| e5c58b9aa | The pages name every table and list that a package config can hold | `the_pages_name_every_list_that_a_package_adds_to` in tests/docs_match.rs, `the_page_says_for_every_table_which_config_decides` in tests/docs_match.rs |
| 67273fc04 | Keep the backslash in CSS that would otherwise end its style element | `a_fix_does_not_end_the_style_element_it_is_in` in tests/html_and_json_rules.rs |
| b010b43fd | Keep a name writable when something beside its script sets it | `a_name_that_is_set_beside_its_script_gets_no_const` in tests/lint_html_scripts.rs |
| 36a6ae5c3 | Leave a JavaScript fix out that joins two statements | `a_fix_joins_no_statement_to_the_line_above` in tests/js_fix_keeps_meaning.rs |
| 2483fec88 | Keep the semicolon that starts the line after a component | `a_component_keeps_the_semicolon_of_the_next_line` in tests/js_fix_keeps_meaning.rs |
| 3d740ffec | Keep an import that a decorated class may need at run time | `an_import_that_a_decorator_may_read_keeps_its_value` in tests/js_fix_keeps_meaning.rs |
| c5b6e3589 | Give the named config of a run a name that clippy takes | - |
| 2f43fbb4f | Leave an import with attributes in one piece | `an_import_with_attributes_is_not_split` in tests/js_fix_keeps_meaning.rs |
| ee3c3a94f | Put the semicolon repair of the component rule back | `a_component_keeps_the_semicolon_of_the_next_line` in tests/js_fix_keeps_meaning.rs |
| e2305a6d5 | Write the line ends of the file in every JavaScript fix | `a_fix_writes_the_line_ends_of_its_file` in tests/js_fix_keeps_meaning.rs |
| e8de3a143 | Take no script out of a quoted attribute of a component | - |
| 8d1d1bfdb | Keep the import that stands in for a missing Python module | - |
| c2d86dabe | --affected lists the package when a folder that it names is gone or linked | `a_folder_or_a_config_that_is_gone_affects_the_package_that_names_it` in tests/pipeline_upstream.rs, `what_lies_behind_a_link_in_a_package_affects_the_package` in tests/pipeline_upstream.rs |
| 126b8a391 | --affected lists the packages that still need a deleted package | `a_package_that_is_gone_affects_the_packages_that_need_it` in tests/pipeline_upstream.rs, `a_deleted_package_runs_the_tasks_of_the_packages_that_need_it` in tests/pipeline_upstream.rs |
| 646381683 | The schema gives [sql] dialect no default of null | - |
| 736447e0c | What a step makes is seen by the later steps that depend on it | `a_step_that_makes_what_a_dependency_reads_is_seen_by_the_steps_after_it` in tests/pipeline_upstream.rs |
| 400d02e0c | Copies of packages in built and hidden folders are no longer read | `a_copy_of_a_package_in_a_built_or_hidden_folder_does_not_hide_the_package` in tests/pipeline_far_folders.rs |
| 86f21b3bc | Leave out an arm that says the same as the last one | - |
| 4550e2d3d | Name the right column in the test about a comment in the style of a drawing | - |
| 0632c5f12 | More files that .NET reads from above a project run the task again | `a_change_in_what_dot_net_reads_above_a_project_runs_the_task_again` in tests/pipeline_far_folders.rs |
| 5d0a4c4e4 | Folders behind more variables of CMake run the task again | `a_change_behind_a_variable_of_cmake_runs_the_task_again` in tests/pipeline_far_folders.rs |
| 23fde19c3 | A tsconfig.json that leads elsewhere through baseUrl runs the task again | `a_change_behind_a_base_or_beside_a_folder_of_a_tsconfig_runs_the_task_again` in tests/pipeline_far_folders.rs |
| ce4e9e6b6 | More paths in a pyproject.toml run the task again | `a_change_in_a_folder_that_a_python_project_names_runs_the_task_again` in tests/pipeline_far_folders.rs, `a_folder_that_a_tool_only_writes_to_leaves_the_task_cached` in tests/pipeline_far_folders.rs |
| 0f8492eab | Four more ways to name something elsewhere run the task again | `a_change_behind_a_form_that_is_written_less_often_runs_the_task_again` in tests/pipeline_far_folders.rs |
| 3b446377d | Settings of rustfmt, Mago and Cargo in the home folder run a step again | `a_format_step_runs_again_when_a_config_in_the_home_folder_changes` in tests/pipeline_around.rs, `rustup` in tests/pipeline_around.rs |
| 1eb10c3ab | A gem that is read only when its folder is there no longer stops the cache | `a_gem_that_is_read_only_when_its_folder_is_there_leaves_the_task_cached_without_it` in tests/pipeline_far_folders.rs |
| 14bd85dcf | Test every built-in step and rasp ci with a config under another name | `builtin_steps_refuse_what_the_named_config_refuses` in tests/pipelines.rs, `builtin_steps_pass_and_are_cached_by_the_named_config` in tests/pipelines.rs |
| 92cc8e998 | Write the repairs the way that clippy asks for | - |
| b1c1e487a | Take the count of hidden warnings in a quiet run out again | - |
| db64cdfb9 | Leave a missing JavaScript file without a format to oxlint again | `a_missing_script_is_refused_in_every_report_of_rasp` in tests/lint_explicit_paths.rs |
| d76e6652c | Join the repairs of both readings of the new base | `a_formatter_step_over_packages_runs_again_only_where_a_file_changed` in tests/pipeline_around.rs, `only_what_a_page_links_to_runs_its_lint_step_again` in tests/pipeline_around.rs |
| df4fa506b | Join the later repairs of check-the-new-base | - |
| 92e5cd6dd | Remember only the members that lead out of the workspace | - |
| 1e14cf150 | Count the folder before a star when no folder fits the import | `a_folder_behind_a_star_inside_of_a_path_affects_the_package_that_imports_it` in tests/pipeline_upstream.rs |
| 5183f1bf0 | Follow extends of a rasp file under another name | `a_config_behind_extends_of_a_rasp_file_under_another_name_counts` in tests/pipeline_around.rs |
| ff873aade | One tag that never ends does not make a quoted script code again | `a_tag_that_never_ends_hides_no_later_quote_around_a_script` in tests/lint_component_scripts.rs |
| 32a0ffe12 | Only a Python file that cannot be read is a failure of the run | - |
| e9e6a7b03 | Leave every missing JavaScript file to oxlint again | - |
| a0b0f276a | A config in a folder below counts beside the one of run --config | `a_config_in_a_folder_below_counts_beside_the_named_one` in tests/pipelines.rs |
| 93ad26191 | Join the repairs of speed of check-the-new-base | - |
| 9eb7898d6 | Never put a stored result back through a link | `a_result_from_the_cache_is_never_written_through_a_link` in tests/pipeline_outputs.rs, `a_link_made_on_purpose_stays_and_the_stored_result_too` in tests/pipeline_outputs.rs, `a_forced_run_replaces_the_stored_result_when_it_makes_a_link` in tests/pipeline_outputs.rs, `a_change_of_outputs_behind_a_link_is_seen_while_a_later_task_runs` in tests/pipeline_outputs.rs |
| 850c78515 | Use what one task listed for another only when it was listed the same way | - |
| c870b3267 | Test what ends together, and what changes during a run | `a_task_runs_again_when_another_one_changes_what_it_reaches_in_the_same_run` in tests/pipeline_far_during.rs, `a_task_that_ends_together_with_the_one_that_changed_its_file_is_not_kept` in tests/pipeline_far_during.rs, `a_task_that_starts_right_after_others_sees_what_a_running_one_writes` in tests/pipeline_far_during.rs, `a_task_that_writes_while_the_folders_are_looked_at_again_leaves_nothing_wrong` in tests/pipeline_far_during.rs, `a_task_at_the_top_that_ends_with_many_packages_changes_no_other_key` in tests/pipeline_far_during.rs, `tasks_that_end_together_do_not_hide_from_each_other_what_they_reach` in tests/pipeline_far_during.rs |
| 125bde761 | Let the config of run --config stand in for the rasp.toml of its folder | `a_step_with_a_named_config_does_what_it_does_with_that_text_in_rasp_toml` in tests/pipelines.rs, `a_spell_step_of_a_folder_runs_again_when_the_project_around_it_changes` in tests/pipelines.rs |
| 306ac1d2f | Join the last repairs of check-the-new-base | - |
| c94d6c8fd | Count every package that a template import can name | `an_import_of_any_package_beside_it_affects_the_package` in tests/pipeline_upstream.rs |
| 63e841102 | Make a folder in a test the way the lints ask for | - |
| 96ed9bd74 | Name things in the new tests the way the lints ask for | - |

## (00) the shared memory of tasks that end together

The note READ-FIRST-SHARED-MEMORY.md asked whether the base has the fault of `complete_all`. Both cases, in both orders of the tasks, and with a task with `inputs = []`, were run with the built programs (six projects each):

| program | wrong "cached" | never cached although nothing changed |
| --- | --- | --- |
| 0.1.10 | 6 of 6 | 0 |
| 8274f3c7 | 0 of 6 | 0 |
| this branch before the repair | 0 of 6 | 1 of 6: `gen` after `app` |
| this branch now | 0 of 6 | 0 |

So the wrong "cached" of the note is **not** in the base: `Known::of` keeps nothing for a folder without manifests, and an entry without manifests was not used for another listing. But the list of an ignored folder went the other way, to the task of that folder itself, and that task was never cached again. And what a lint step reads of a folder (`around.beside`, by kinds of files, without manifests) lay under the same key as a task with exactly these patterns; that needs a task at the top of the repository with the same patterns in the same order, so it is a guess from reading, closed all the same. Repaired in **850c78515**: how a folder was listed is part of its key. The two cases are a test in tests/pipeline_far_during.rs; with the guard taken out it is red, and so is the unit test.

The memory is still cleared once for all tasks that ended, not once for each, because then 100 packages that end together read everything 100 times.

Every place that reads or writes the shared memories, and what it expects under its key:

| memory | key | written by | read by | what must hold |
| --- | --- | --- | --- | --- |
| `Hashes.fresh` | folder, inputs, outputs, listing | `of` (own files of a task, files of the project for check, lint, schema, spell), `shared_by_packages`, `Around::beside` | the same, `get` in `watch` and `doubt`, `read_before` | `Own`: the files that git does not ignore, with manifests. `OwnOrIgnored`: the same, or the ignored ones when all are ignored. `WithoutManifests`: only hash, names and looks; never given to a task |
| `read_before` | the same with the other listing | - | `of`, `checked` | both listings are equal only when the folder is not ignored as a whole; an entry without manifests is read again |
| `Hashes.packages`, `places` | the same | `upstream`, `steps` | `read_at`, `get` | checked in this round, or nothing of it changed since (`Kept`) |
| `Hashes.upstream` | number of the task | `upstream` | the same | the graph does not change in a run |
| `Hashes.looked` | folder, workspace | `direct` | the same | the same content (by pointer, so the same listing), and this round or unchanged files |
| `Hashes.steps` | address of the package, inside a workspace or not, name of the task | `steps_of` | the same | this round; tasks of one name have one `inputs`, the address lives as long as the run |
| `Hashes.listed` | folder | `read_listed` | the same | dropped at a start, an end, a restored result and while anything runs (WK3) |
| `far::Memory.folders` | folder, workspace | `remembered`, only with at least one manifest | `of` | `of` without manifests answers "nothing" before it looks, so an ignored folder neither writes nor reads the entry of the other listing |
| the other maps of `far::Memory` | a path, or a folder and a pattern | the reader of manifests | the same | one file or folder, read as it is; no task is part of the answer |
| `Around.seen` | kinds of files; folder | `together`, `settings_in` | the same | the files of the repository |

`far` and `around` are forgotten with the first key after `hashes` was cleared.

Taken over from 0.1.11: **9eb7898d6**, with its tests, and its test file about changes during a run. **0.1.11 itself needs one correction:** there `--force` deletes the older result before the new one is written, and a second build with the same cache folder fails to put it back in between ("cached output ... is missing"). `builds_that_share_a_cache_never_restore_a_cut_output` was red with these three lines. Here the older result stays until the new one is there. Two lint errors of its tests (`create_dir`) are corrected too.

A second reading of the repairs after the join, by the same independent reader:

| file | input | what happened | how sure | from | repaired in | before the merge |
| --- | --- | --- | --- | --- | --- | --- |
| src/lint_javascript.rs | `rasp run s --config ../team.toml` from a folder below | the lint step passed with the defaults, or with the rasp.toml beside it | proven | this branch | 125bde761 | **yes** |
| src/config.rs, exec.rs | a step with `cwd` outside the folder of the named file | check and spell looked at the folder of the file and passed | proven | this branch | the same | **yes** |
| src/config.rs | a step in a package with its own rasp.toml, with a named file | it looked at the whole project | proven | this branch | the same | yes |
| src/tools/proto_breaking.rs | the named file excludes a folder whose rasp.toml is broken | a lint step ended with exit 2 | proven | old | the same | no |
| src/pipeline/step.rs | a `spell` step with `cwd = "pkg"`, a file beside pkg changes | "cached", green | proven | old, also in 0.1.10 | the same | yes |
| src/workspaces/far | `"@l/*": ["../../packages/*/src"]` and import(`@l/${x}`) | a package beside it does not count: "cached", not in `--affected` | proven | old | c94d6c8fd | no |

## (0) the join with check-the-new-base

Someone other than the one who joined read d76e6652c, with the program of it and the program of the base.

| file | input | what happened | how sure | from | repaired in | before the merge |
| --- | --- | --- | --- | --- | --- | --- |
| src/workspaces/far/mod.rs, manifests.rs | `paths` with a star inside (`../libs/*/src`) and the folder is made by a step of the same run, is deleted, the alias has text behind its star, or the import is a template | a wrong "cached"; `--affected` says 0 packages | proven | the repair of check-the-new-base, which takes the effect of this branch away for this form | 1e14cf150 | **yes** |
| src/pipeline/around.rs, step.rs | `rasp run --config team.toml lint`, team.toml extends ../far/a.json, that extends ./deep/b.json, which changes | the step stays "cached" and green | proven | the join: one side gives the named file to the steps, the other follows extends only from rasp.toml | 5183f1bf0 | **yes** |
| src/workspaces/far/above.rs | a root package.json that lists 1,600 packages one by one | `rasp plan` 8.8 s and 541 MB, base 3.2 s and 130 MB | proven | this branch (736447e0c) | 92e5cd6dd | yes |
| partial_loader/mod.rs | a tag without an end, later `<p title="<script>..</script>">` in .vue, .svelte, .astro | the quoted text is linted as code | proven | the join | ff873aade | no |
| partial_loader/mod.rs | `<a href="x>` without the closing quote, then a real script that holds `"b->"` | the script is not linted | proven, needs broken markup | this branch (e8de3a143) | open | no |
| src/workspaces/far | `"baseUrl": ""`, or an absolute path, with `paths` that lead out | the far folder does not count | proven | old, also in the base | open | no |
| src/workspaces/far/mod.rs | a link in a package to a folder such as /usr | `--affected` walks it, 0.5 s in place of 0.03 s | proven | this branch (126b8a391) | open | no |

The whole test suite found three more faults, all made by repairs of this branch:

| repair | what was wrong | now |
| --- | --- | --- |
| 7e79f7dcc, a Python file that is not UTF-8 | files with a syntax error were listed as failed too, and not when they came from the cache | 32a0ffe12 |
| 453ecf089, quiet run with too many warnings | with an error in a Python file it listed warnings that `--quiet` hides | taken out in b1c1e487a |
| a6e32c13e, a missing JavaScript file | against `a_missing_explicit_script_still_reaches_oxlint` | taken out in e9e6a7b03 |

## Across the areas

| file:line | input | what happens | expected | how sure | new or old | repaired | before the merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/spell/settings.rs:125 | `files = ["docs/*.{md,txt}"]` in `[spell.types.notes]` | accepted, and no file ever matches, so its words are reported. `docs/*.md` is refused with a message | the same message | proven | new (90eb753b) | 396650f56 | no, but cheap |
| src/fmt/biome/kept.rs:177, :189, :241 and src/workspaces/far/manifests.rs:172, :176 | `cargo clippy --all-targets -- -D warnings` with 1.100.1, the version that CI takes | 6 errors (one more in tests/pipeline_far.rs), so the CI job for clippy is red | clean | proven | new | d663fea0f | yes, CI would be red |

The released program 0.1.10 beside the new base on 15 public projects (express, svelte, vue core, starlight, flask, requests, gin, ripgrep, laravel framework, rubocop, gson, jekyll, Alamofire, handlebars.js, base-ui), each with `fmt`, `fmt` again with `--check`, `check`, `lint` and `lint --fix`: the same exit codes and the same files everywhere but for two wanted things. Scripts without an extension are checked and formatted now (7 files in jekyll, 4 in ripgrep, 1 in laravel), and two findings of no-useless-escape about `<\/` in Svelte files are gone.

## (1) lint --fix and the rules

The JavaScript, Python, CSS and page fixes hold up well (no panic, no broken syntax, no lost comment in several ten thousand mutated rule examples and 920 files of public projects); ten faults were proven, nine are repaired, and two of those broke web pages and must be in before the merge.


| file:line | input | what happens | expected | how sure | new or old | repaired in commit | must be in before the merge |
|---|---|---|---|---|---|---|---|
| crates/rasp-oxc-linter/src/rules/eslint/prefer_const.rs `should_be_const` | `html = true`, `prefer-const`, page `<script>let b = 2;</script><p onclick="b++">` or a second `<script>b = 3</script>`, `rasp lint --fix` | writes `const b = 2`, the click then throws a TypeError | leave `let` | proven | rule old, scripts in pages new in 0.2.0 | b010b43fd | yes: a safe fix breaks working pages |
| src/rules/by_language/biome.rs `styles` | `css-useless-escape-in-string`, `<style>a::before{content:"<\/style>"}</style>`, `rasp --fix` | writes `</style>` into the element, which ends there; the rest of the CSS becomes page text | leave the backslash | proven | rule new in 0.2.0, older than the range | 67273fc04 | yes: breaks a page |
| crates/rasp-ruff/src/careful.rs `holds_a_needed_import` | module with only `try: from tomllib import loads` / `except ImportError: from tomli import loads`, default rules, `rasp lint --fix` | removes the fallback and leaves `pass`; modules that import `loads` from it fail on an older Python | keep it unless --unsafe-fixes | proven | old (ruff 0.16.9 does the same) | 8d1d1bfdb | wanted: default rules, common file |
| crates/rasp-oxc-linter/src/rules/typescript/consistent_type_imports.rs | `import { Dep } from "./dep"` named only in the constructor of an `@Injectable()` class, `--fix` | writes `import type { Dep }`; with emitDecoratorMetadata the class can no longer be injected | not a safe fix there | text proven, run time effect is known TypeScript behaviour, not run | old | 3d740ffec | wanted |
| crates/rasp-oxc-linter/src/fixer/readable.rs | no semicolons: `const a = b` / `!!(c ? d : e) ? f() : g()` with no-extra-boolean-cast and `--fix`; `console.log(a);` above `[1].map(a)` with no-console and `--fix-dangerously` | the next line joins the line above: `b(c ? d : e)`, `b[1].map(a)` | leave the fix out | proven, more than ten rules | old | 36a6ae5c3 | wanted |
| crates/rasp-oxc-linter/src/rules/react/function_component_definition.rs | `const Shop = () => {..}` above `;[1].map(Shop)`, `--fix-suggestions` | drops the `;`, same join | keep the `;` | proven | old | 2483fec88 | no |
| same file as row 4 | `import A, { type B, C } from "./a" with { type: "json" }`, `--fix` | splits the import, one half loses `with` | leave it | proven | old | 2f43fbb4f | no |
| no_var.rs, prefer_const.rs | `var n = 1` in Vue or Svelte with `@click="n = 2"`; `let n = 0` in Astro with `{list.map(() => n++)}` | writes `const`, the template can no longer set it | `let` | proven | old | b010b43fd | no |
| fixer/readable.rs | CRLF file, more than ten rules such as `import/newline-after-import`, `--fix` | new lines end in LF, mixed file (551889f9 repaired one rule only) | CRLF | proven | old | e2305a6d5 | no |
| loader/partial_loader/html.rs `length_before_a_script` | Vue file with `<p title="<script>debugger;</script>">` above two real scripts | attribute text is linted as the first script, the last real script is not read | read the real scripts | proven | old | e8de3a143 | no |
| crates/rasp-oxc-linter/src/utils/biome.rs `run` | JavaScript that Biome's parser refuses, such as `if (a) function f() {}` | every `biome/*` rule is silent and the run says `no problems` | name the file as not checked | proven | old | no: open | no: none of 10,869 files of public projects was hit by it |
| loader/partial_loader (Astro) | a line `---` inside a template literal of the frontmatter | taken as its end, loud error "Unterminated string" | read on | proven | old | no: open | no: rare and loud |
| loader/partial_loader/mod.rs `find_script_start` | Vue file with 15,000 times `<b <script-x>` | 33 s in a debug build, grows with the square | linear | proven | known open point | no | no |
| tests/html_and_json_rules.rs:797 | `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` | fails at 8cbeeaabe without any change of mine: expects column 13, the unit stands in 14 | 14 | proven | new in the range (17d42c48) | 4550e2d3d | yes, that commit |

Note on `prefer-const` in Vue and Svelte: neither the base nor oxlint 1.100.0 reports it there at all (checked with both), so nothing is hidden by the repair.
Not checked: the test suites of public projects after a fix. Running them was refused by the permission system; instead the copied sources were parsed and compared before and after.

## (2) fmt and the languages

The formatters kept code and text in all of about 115,000 formatted files and mutants; I found one new quadratic step, one setting that leaves nothing out, one wrong size in the editor and missing entries in DIVERGENCES.md, and repaired all four.

| file:line | input | what happens | expected | how sure | new or old | repaired in commit | before the merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/fmt/discover.rs:1237 | `[fmt] exclude = ["./*.js"]` in the top rasp.toml, or in web/rasp.toml when there is no rasp.toml above | a.js is rewritten although it is excluded. With a rasp.toml above web the same table works. `!./keep.js` has the same fault | the same meaning everywhere; the release notes say that paths such as ./*.js work in the [fmt] of a package | proven | the top table is old, the half repair 96ad900b is new | 9a99bf8c5 | yes: files that the table leaves out are rewritten |
| crates/rasp-oxc-formatter/src/unread.rs:16 and :51 | a .ts file with many `// constructor` comments (16,000 lines, 240 KB) | more than 25 s in a debug build; 15.1 billion instructions for 4,916 lines | time in proportion to the size (now 0.084 billion) | proven | new | e378b8f0a | yes, small and safe |
| src/fmt/discover.rs:375, src/lsp/worker.rs:500 | editor, Python, `max_size = 30`, file on disk 100 bytes, text in the editor 10 bytes | the text is not formatted, the size on disk counts. Other languages count the text in the editor | the text in the editor counts | proven | new (079e7744) | bb797b52d | no, but cheap |
| DIVERGENCES.md | Go `// +build` notes, `srcset`, Markdown `&#10;`, Javadoc `</p b`, comments that Biome drops, `{#await p then v}{/await}` | rasp prints something else than the original tool on purpose, and the page does not say so | an entry for each | proven with the original programs | new | f729932a5 | no |

Open
- Old and not repaired: `[[fmt.overrides]] files` takes no `!` (there is exclude_files), and `src`, `src/` and `/src/**` match nothing there.
- Old and not repaired: Svelte refuses a comment in front of the name in an await block.

## (3) cache, plan, affected, far folders, watch and the daemon

No wrong "cached" and no gap in `--affected` that I found is worse than in 0.1.10 (a Gemfile condition that stopped the cache and a slow `**` member are new), but `--affected` left packages out after a deletion and behind symbolic links, a step that creates what a dependency reads was followed by a wrong "cached", and several usual forms of .NET, CMake, tsconfig and Python stayed cached after a change. All of this is repaired.

What held, in about 200 tries: the common forms of npm, pnpm, yarn, Cargo, Go, uv, Poetry, Gradle, Maven, SwiftPM, Dart and Composer; odd file names; same size and time; cycles and link loops; files that change during the run; four runs at once; files that cannot be read (also not as root); the daemon against a cold run (26 comparisons); up to 400 packages. Each row was run as: run, run (cached), change, run, revert, run.

| file:line | input | what happens | expected | sure | new/old | repaired | before merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/pipeline/kept.rs `direct` | one `rasp run` with several steps, app needs the package lib; a step in the middle creates the far folder, the extended config, go.work, Directory.Build.props or .cargo/config.toml that lib reads, and its content differs in the next run | the step after it is cached under the old key | runs again | proven (pnpm overrides were right) | the kept answer is new in the range; 0.1.10 had the same result because it did not read these forms | 736447e0c | yes, a wrong cached in the code that the range adds |
| src/workspaces/far/mod.rs `Users::of` | app has `link:../ext/lib` or `extends: ../conf/base.json`; the folder or file is deleted, renamed or cannot be reached | `--affected` lists no package, so CI is green although app is broken | app | proven | old, also in 0.1.10 | c2d86dabe | yes, a broken project is green |
| src/workspaces/far/mod.rs `Users::of` | app/src is a symbolic link to ../shared and shared/a.js changes; a linked file; a link inside a far folder; a link that now leads elsewhere | the cached task runs again, but `--affected` leaves app out | app | proven | old, also in 0.1.10 | c2d86dabe | yes |
| src/workspaces/mod.rs `affected` | a whole package is deleted and others still need it (tried in the public projects vuejs/core, base-ui, svelte and ripgrep: @vue/runtime-core, @base-ui/utils, svelte, grep-matcher) | `--affected` lists nothing, in ripgrep only the root | the packages that need it | proven | old | 126b8a391 | yes |
| src/workspaces/far/above.rs `expanded` | pnpm member `../libs/**`, and a copy of the package in libs/l/target or in a hidden folder | the copy takes the place of the real package, the task is cached after a change in libs/l. Also slow: 200 packages and 3,000 folders in target take 3.3 to 6.4 s, with `../libs/*` 0.2 to 0.5 s | runs again, folders are listed once | proven, 3.26 s before and 0.15 s after | new | 400d02e0c | no, but cheap |
| src/workspaces/far/above.rs OF_DOT_NET, manifests.rs `attributes`, `with_properties`, `dot_net` | NuGet.Config in its usual spelling or .editorconfig above a project; `<ProjectReference Include='..\lib\lib.csproj' />`; `GetPathOfFileAbove('x.props', ...)`; a key file or rule set | cached | runs again | proven | the reader is new, 0.1.10 did not see it either | 0632c5f12 | no, but cheap |
| src/workspaces/far/manifests.rs `cmake` | `get_filename_component(ROOT ${CMAKE_CURRENT_SOURCE_DIR}/.. ABSOLUTE)` and `${ROOT}/lib`; `${CMAKE_SOURCE_DIR}/../x` in a folder below; `list(APPEND CMAKE_MODULE_PATH ...)` | cached | runs again | proven | as above | 5d0a4c4e4 | no, but cheap |
| src/workspaces/far/manifests.rs `type_script` | `extends: "../conf/base"` with a folder conf/base beside conf/base.json; `baseUrl: ".."`, own or inherited, with imports such as libs/shared/x | cached | runs again | proven | as above | 23fde19c3 | no, but cheap |
| src/workspaces/far/manifests.rs `of_python`, `toml_path`, `format_of` | Hatch `{root:parent:uri}` and `{root:uri}/..`; `[tool.ruff] extend`; Poetry `from`; Hatch force-include; setuptools `where`; requirements/dev.txt and requirements.in | cached | runs again | proven | as above | ce4e9e6b6 | no, but cheap |
| src/workspaces/far/above.rs `crates_above`; manifests.rs | rust-toolchain.toml above a crate without a workspace; Composer autoload `../src/`; `cd ../lib` in a Makefile; `file:../my%20lib` | cached | runs again | proven | as above | 0f8492eab | no, but cheap |
| src/pipeline/step.rs HOME_CONFIGS | `rasp run fmt`, then ~/.rustfmt.toml, ~/.config/rustfmt/rustfmt.toml or ~/.config/mago.toml changes | cached, with --force it fails. The page Pipelines says that configs in the home directory count | runs again | proven; ~/.cargo/config.toml is a guess and was added too | old | 3b446377d | no, rare |
| src/workspaces/far/code.rs `expression` | `gem "x", path: "../x" if Dir.exist?("../x")` and ../x is not there, as in the Gemfiles of rubocop and jekyll | the task is never cached: "names a folder above the repository", because the condition is read as a part of the path | cached, and ../x counts as soon as it is there | proven | new in the range | 1eb10c3ab | no, but it hits well-known projects |
| package.json scripts and `run` | `"build": "node ../scripts/b.mjs"`, `run = "sh ../scripts/b.sh"`, and the script changes | cached | the page Pipelines says that only paths which a manifest names are seen, so this is a wish | proven | old | no | no |
| src/workspaces/far | overrides `react: "workspace:lib@*"`; `${configDir}/../x` in tsconfig; CMakePresets `include`; setup.cfg `file: ../x`; uv.toml above; `include` in .cargo/config.toml and a vendored source; Deno, just and Bazel; jest or tsup config that names `../x` | cached | runs again | proven | old gap | no | no, rare |
| src/selection.rs `untracked` | a new file that git does not track inside a submodule | `--affected` does not list the package | the package | proven | old | no | no, rare |
| src/pipeline/scene.rs | an `extends` file that is missing, appears and vanishes again while the task runs | the result is stored | not cached | proven | old | no | no, contrived |

## (4) rasp.toml, config migrate, hooks, rasp schema

Verdict: no case loses code, unstaged edits or staged content; seven proven faults in migrate, hooks migrate and lint are repaired in seven commits, and the three marked yes should be in before the merge.

| file:line | input | what happens | expected | how sure | new or old | repaired in commit | must be in before the merge |
|---|---|---|---|---|---|---|---|
| src/migrate/python.rs `Writer::set`, `extend` | rasp.toml with `[lint.python.lint] select = ["F"]` and `.flake8` with `select = F,E501`; or `[fmt] print_width = 80` and `[tool.black] line-length = 120`; `rasp config migrate --remove-sources` | says "imported", deletes the old config, but rasp.toml wins: E501 of Flake8 is no longer found, Python is wrapped at 80 | named as not imported, the old config stays | proven beside flake8 and black | old | 42c04b6d0 | yes: findings vanish without a word |
| src/cli.rs `lint_with` (the call of `oxlint::run`) | `[lint] deny_warnings = true` only in web/rasp.toml, a warning in web/index.js, `rasp lint --format stylish` (also default, checkstyle, agent) | ends with 0; json, github, unix, sarif, gitlab, junit end with 1 | 1 in every format, as b926513c says ("in every kind of run") | proven | new (the setting of a package came in the range) | 89e87f8f8 | yes: CI stays green |
| src/hooks/migrate.rs:1476, 1009 | `.pre-commit-config.yaml` with `<<: *common` that holds `files` and `exclude` | the filters are lost without a note and the file is deleted; lefthook names `<<` and keeps its file | the merged keys count, as in pre-commit | proven | old | 027e053c5 | yes: cheap, and the hook runs on other files |
| src/migrate/python.rs `"exclude"` of Flake8, line 794 | `exclude = ./setup.py` (and `**/setup.py`) | becomes `setup.py`: sub/setup.py is no longer linted (and with `**/`, the file at the top) | only the files that Flake8 leaves out | proven beside flake8 | new (b6f82f605) | 84d9fabab | no, but it hides findings |
| src/write.rs `put_back`, src/migrate/mod.rs `Originals::put_back` | `.prettierrc` with mode 0600; Ctrl-C during the proof, or a plain run whose proof fails | the file comes back with mode 0644 | the mode stays | proven (18 of 60 random Ctrl-C, and each failed proof) | new (the putting back came in the range) | 5f32bd50d | no, small |
| src/migrate/eslint.rs `import` | `ignorePatterns: ["src/*"]` and `.eslintignore` with `!src/a.js` | src/a.js is no longer linted, nothing is named, .eslintrc.json is deleted | named as not imported | proven beside ESLint 8 | old | dcf432676 | no, rare |
| src/cli.rs `engine_args` | `rasp lint -cruff.toml`, `-c=ruff.toml`, or `-c gone.toml` in a project with only Python | the flag is dropped without a word, other rules are used | as `--config ruff.toml`; exit 2 for a missing file | proven | the two spellings were dropped before too, `-c FILE` for ruff is new | fe9ae6638 | no, cheap |

Open, low, not repaired:

| where | input | what happens | how sure | new or old |
|---|---|---|---|---|
| src/schema, `rasp schema` | `[pipelines.ci]` without `tasks`, `print_width = 0`, `[schema] mappings` with empty files, a custom rule with id "", `[deploy]` without recipe or run | the schema accepts it, rasp refuses it with exit 2. Never the other way round | proven | old |
| src/hooks/migrate.rs, simple-git-hooks | package.json with `"prepare": "simple-git-hooks"` | the script stays and prints an error at each npm install (exit 0, the hooks of rasp stay). For husky it is removed, for lefthook it is named | proven | old |
| src/migrate/python.rs, Black | `[tool.black]` without line-length and `[fmt] print_width = 100` | the default width 88 of Black is not named. rasp fmt wraps at 100 before and after the move | proven | old |
| src/migrate/python.rs, Black | committed `build/` folder | Black leaves it out by default, rasp fmt formats it, before and after the move | proven | old |
| src/migrate/python.rs, isort | `force_sort_within_sections = true` and both `from . import a` and `from .. import b` | ruff sorts `..` first, isort `.` first: a loud new finding, not named | proven | old |
| src/hooks/migrate.rs, lefthook | globs such as `*.JS` or `**/*.js` | lefthook ignores the case and needs a folder for `**/`; rasp does not | proven with lefthook 2.3.3 | old |
| src/migrate/biome.rs | overrides with only negated includes, `!**/gen` inside overrides, a language turned off and a later override with a formatter | Biome and rasp read these differently, before and after the move alike | proven | old |
| rasp.toml `[[overrides]] files = ["!src/**"]` | a list with only an excluded pattern | never matches, without a word | proven | old |
| src/hooks/run.rs `set_aside_unstaged` | two runs start at the same moment | the list of partly staged files could be read while another run has the edits aside | GUESS, 225 rounds of three runs at once did not show it | new |

What held: 1700 random hook runs (edits, renames, deletes, links, modes, CRLF, commit -a, commit path, amend, failing, killed), 180 random kills during a commit, 225 rounds of three runs at once, merge commits with conflicts, a linked worktree; 200 random ESLint, 200 Prettier, 300 Biome configs, 34 Black and 26 Flake8 exclude patterns, about 400 isort configs, each beside the original tool; 110 random kills of migrate; second runs; CRLF, BOM and comments.

## (5) docs, messages, exit codes, report formats

No page hides a broken project behind a wrong sentence, but the program did: `rasp run --config FILE` was green on a project that FILE refuses, and `--config FILE` broke every SQL file; the first is older than the range, the second is new in it, and both are repaired here.


| file:line | input | what happens | expected | how sure | new or old | repaired | before the merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/tools/sql_config.rs:11 | `rasp lint --config team.toml` or `rasp fmt --config team.toml` with any `.sql` file, team.toml has no `[sql] dialect` | `sqruff crashed`, no SQL file is checked or formatted, exit 2. The helper is sent `"dialect": null`, which it refuses | the file is linted | proven, tried again with both programs on a clean and on a bad file | new: 0.1.10 lints and formats both files correctly with the same flag | 5ad8d36f6 | yes: 0.2.0 makes `--config` the one way to name settings |
| src/pipeline/exec.rs:429 | `rasp run --config team.toml` (also `rasp ci`), team.toml sets rules to `error` | the steps start without the file, pass and are cached, while `rasp check --config team.toml` exits 1 | the steps read the named file | proven | old | e18b69972 (`loc` has no `--config`; the page says so) | yes: a broken project is green |
| src/cli.rs:2622 | `rasp lint --output-format json` with a Python file that is not UTF-8 | exit 2, but `"complete": true`, `"failed": []`, SARIF `executionSuccessful: true` | complete false and the file in `failed` | proven | old: 0.1.10 has `"failed": []` as well; the field `complete` is new and was wrong from the start | 7e79f7dcc | yes, cheap: a report says complete and is not |
| src/cli.rs:1582 | `rasp lint nope.js --output-format json` (sarif, gitlab, junit, github) | `No files found to lint` and half a report of oxlint, exit 1 | `no such path nope.js`, exit 2, as for `nope.py` | proven | old, and asked for by `a_missing_explicit_script_still_reaches_oxlint` | no: a6e32c13e was taken out again in e9e6a7b03; open, to be decided with that test | no |
| src/cli.rs:2447 | `rasp lint --quiet --max-warnings 0 a.js` with one warning | `no problems` and exit 1 | the number of warnings | proven | old | no: 453ecf089 repaired it, but with an error in a Python file it listed warnings that `--quiet` hides; taken out again in b1c1e487a | no |
| src/pipeline/exec.rs:592 | `rasp lint --config s/team.toml --output-format json` from the folder above `s` | `"root"` is `.../s`, the path of a JavaScript finding is `a.js`, which is not there | the full path, as other linters give | proven | new: 0.1.10 refused the same command with exit 2 when there were JavaScript files | b1ddb97a3 | no |
| src/rules.rs:749 | `"ruff/F401" = "off"` or `no-debugger = "off"` under `[rules]` | "is not set by rasp.toml", or only "unknown rule" | the message names the table in rasp.toml | proven | old words, untrue since 0.2.0 | d0274b2ae | no, but cheap |
| src/python.rs, src/deadcode/mod.rs, src/tools/swift.rs | `rasp lint/fmt/deadcode --help`, the SwiftFormat warning | `--config` does not say that it takes a file with settings of rasp, oxlint's formats are missing, the warning asks for a file where `[fmt.swift]` is enough | as the pages say | proven | old words, incomplete since 0.2.0 | df01592c8 | no |
| site: maintaining-config, monorepos, cache, check, ci, config | read against the program | lists without `[spell]`, `[deadcode]`, `[deploy]`, `fmt.exclude`; "every task that passes" is cached; `files.exclude` relative to the root; a sample without one line | as the program does | proven | partly new | e5c58b9aa | no |
| src/pipeline/exec.rs (`parse_fmt`) | `rasp run fmt --report sarif` with a Python file that fmt cannot read | the run is red, but the SARIF report says `executionSuccessful: true` and GitLab is `[]` | the file is named in the report | proven | old | no | no: the exit code is right |
| src/pipeline/exec.rs (`parse_fmt`) | the `fmt` step of `rasp run` and a file name with a newline | the report names `new/x0Aline.js` | the real name | proven | old | no | no, rare |
| `rasp deadcode --reporter github-actions`, `markdown`, `compact` | a file name with a newline or a control character, or `back\slash.ts` on Linux | raw control characters, a broken list, `back/slash.ts` | the name made visible | proven | old | no | no, rare |
| `rasp run -j 0` | | taken as 1 without a word | an error, or the page says it | proven | old | no | no |
| `rasp lint` with a dangling symlink in a walk | | skipped without a word | named, or the page says it | proven | old | no | no |
| `debug-leftovers` | `console.log(1);debugger` on one line | only the first is found | both | proven | old | no | no: oxlint finds the second |
| `a.py was not checked: is left out by ...` | a named file that `files.exclude` leaves out | the sentence has no subject after the colon | plain words | proven | old | no | no |
| src/pipeline (cache key) | a build of rasp with another behaviour but the same version number, in a project where the older one ran | the older build's stored pass is used, e.g. the pass that ignored `--config` | only development builds are affected, the key holds the version | proven | old | no | no: 0.2.0 has another version than 0.1.10 |
