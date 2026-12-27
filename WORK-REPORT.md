WORK IN PROGRESS, NO VERDICT YET. Still open: parts 2 and 3 of the test suite in the mode of CI, the whole suite without CI, the new tests 30 times idle and busy, clippy for this machine, Windows and macOS on the last state.

# Review of train-69 (RV69)

Base of the difference: origin/train-67-2 (02b0571). Reviewed: origin/train-69 (ed69aeb).

## Repairs on this branch, one commit each

The tests named here fail with the binary of train-69 (checked by running them against it).

1. `unicorn/no-useless-spread`: `return[...Object.keys(x)]` became `returnObject.keys(x)`; copies that fill holes or read getters were removed. Tests: a_repair_keeps_the_word_before_it_apart, a_copy_that_fills_holes_or_reads_getters_stays
2. `unicorn/prefer-single-call`: calls on a destructured variable were joined. Test: calls_of_push_on_a_part_of_an_array_stay_apart
3. `unicorn/prefer-class-fields`: the value of `#bar` went to `bar`. Test: a_private_field_and_a_public_one_of_the_same_name_are_two
4. `unicorn/prefer-dom-node-dataset`: another attribute for `data-a-1`. Test: a_dash_before_a_digit_or_a_dash_stays_in_the_name
5. `unicorn/prefer-query-selector`: names with an escape or a no-break space changed. Test: a_name_is_put_in_a_selector_as_it_is
6. `unicorn/require-module-specifiers`: a `;` that the next line needs was dropped. Test: the_end_of_the_statement_before_an_empty_export_stays
7. `unicorn/prefer-at`: `new a.at(-1)()`, and `at` for `charAt`. Test: at_is_not_written_where_it_does_another_thing
8. names of `jsPlugins` rules reached the terminal raw. Test: the_name_of_a_rule_reaches_the_terminal_as_text
9. nested `.oxlintrc.json` files were read in the order of a hash of their paths. Test: the_place_of_a_project_does_not_decide_what_a_plugin_of_a_parent_does
10. PHP: `"\"$é"` lost its variable in `rasp fmt`. Test: a_variable_behind_a_backslash_stays_in_its_string_too
11. docstring code with tabs in a notebook needed two runs of `rasp fmt`. Test: code_in_a_docstring_of_a_notebook_settles_in_one_run
12. the new guard for comments left out repairs that only indent a comment again. Test: a_comment_that_only_moves_to_another_column_does_not_stop_a_repair
13. `rasp fmt` wrote `tabindex` for `tabIndex` in templates of `htm` when the file loads it with `require` or `import()`. Test: an_htm_template_keeps_the_case_of_its_properties, made longer
