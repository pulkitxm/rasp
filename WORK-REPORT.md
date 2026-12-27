DRAFT, the checks of the merge still run

# Review of land-68, and of stack-68 (land-68 on top of main at 6d9502287)

## Repairs, one commit each

Every test below was seen to fail without its repair, except the one for Windows (4), which was found by reading.

1. **`rasp deadcode` never ended** when two `tsconfig.json` files extend each other through a path such as `./a/../tsconfig.json`. Each file is now read once. Test: `configurations_that_extend_each_other_end`.
2. **`rasp deadcode` read files outside of the project** that `package.json` names for a tool (`publishConfig.exports`, preconstruct, msw, electron-builder). Test: `a_manifest_names_no_file_outside_of_the_project`.
3. **Control characters of a config reached the terminal** in warnings of `deadcode` and `env check`. Test: `a_text_of_the_config_in_a_warning_sends_nothing_to_the_terminal`. After the merge with main the repair uses main's helper `style::visible`, so there is only one way to do this.
4. **A test of the batch could not pass on Windows**: `tests/honest_options.rs` expected the settings of the daemon to be read, and Windows has no daemon. That part is now a Unix test of its own.
5. **`rasp check --rule ruff/F401` or `oxlint/...` checked nothing and said clean.** It is now refused with the name of the command that reports the rule. Next to rules that check does run, the other rule gets a warning, where it was dropped in silence. Test: `check_names_each_rule_that_only_lint_runs`. (Two commits: the first refused the mix as well, which `tests/rule_ids.rs` forbids.)
6. **`rasp deadcode --fix` could join two statements** when it removed an `export {}` list whose start was the only thing that ended the line above. It leaves a `;` there. Test: `a_list_that_ends_the_statement_above_it_leaves_a_semicolon`.
7. **`rasp lint --fix` wrote PHP that the PHP of a package cannot read**, when one mago config lies above packages with older `php` requirements in `composer.json`. Fixes are now held back per folder. Test: `a_fix_writes_no_syntax_that_the_php_of_a_package_below_a_mago_config_refuses`. `DIVERGENCES.md` names the versions.
8. **`python3.14t` in a shebang of a `.sh` file was not known**, so the file went to ShellCheck as a shell script. Unit test in `src/tools/shell/other.rs`.
9. **A fault this batch brought in: a Markdown file with labelled math inside of an open block was left unformatted** ("still changes after 16 runs"). Test: `a_label_behind_dollars_that_end_no_block_is_content`.
10. **`@babel/preset-env` was called unused** when the config of Babel names it `@babel/env`; `--fix` would have removed it. Knip knows the short name. Test: `a_preset_of_babel_is_used_by_its_short_name`.
11. **More warnings sent control characters to the terminal**: the `example` file of `[env]`, locales without a file, names of files that could not be checked or formatted, and failures of linters. Same test as 3, with four more cases.

The first commit takes out the report of the batch.

State: all 9,406 tests of the merged tree pass with `CI=true GITHUB_ACTIONS=true` and all parity tools.
