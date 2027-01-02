# check-the-new-base (WK3)

**State: work in progress.** Base: `origin/settings-with-all-reviews` (8274f3c7). Each number is written here as soon as it exists. What the base itself changed stands in its own report: `git show 8274f3c7:WORK-REPORT.md`.

**Must be in before the merge of #1095:** 092d8943 (a small manifest takes all memory), f3f2018b and 7fd840a0 (a wrong "cached"), 2a1802f9 (scripts of components that are not linted).

## What was missing from 0.1.11, and is repaired

Each test was run on the unpatched base first and failed there, unless the table says otherwise.

| Fault of the base                                                                                                                                                     | Commit   | Proof                                                                                                                         |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------- |
| A `CMakeLists.txt`, .NET project or `Package.swift` whose values hold the one before twice: a cached task takes more than 9 GB within 23 seconds                      | 092d8943 | `a_manifest_whose_values_grow_with_every_line_ends_soon`                                                                      |
| `"@x/*": ["../*/src"]` in a tsconfig.json leads to no folder, so a task stays cached after a change in the package that it imports                                    | f3f2018b | `a_name_with_a_star_inside_of_its_path_counts`                                                                                |
| A path with a drive or a backslash in front does not lead out of its folder (Windows)                                                                                 | f3f2018b | a unit test of the function; the base has the older function, read and not run                                                |
| A lint step stays cached after a change in a config that is extended by one from `[lint.javascript]` extends, or that `inherit_from` of RuboCop names with a pattern  | 7fd840a0 | `a_config_behind_extends_in_rasp_toml_or_behind_a_pattern_counts`                                                             |
| Data scripts (ld+json, import maps) in Svelte, Vue and Astro are linted as JavaScript or hide the script of the component; a script behind two empty ones is not read | 2a1802f9 | five tests in `lint_component_scripts`                                                                                        |
| `hooks migrate --remove-sources` deletes a pre-commit config with `verbose` or `log_file`                                                                             | 5b95ae5f | `a_pre_commit_config_with_a_key_that_was_not_imported_stays`                                                                  |
| `config migrate --remove-sources` does not name a `[tool.isort]` that isort never read, and deletes an `.eslintrc` that a package.json below extends                  | 4c194933 | `a_config_of_isort_that_isort_never_read_is_named_and_kept`, `eslint_settings_with_unclear_options_or_readers_below_are_kept` |
| `rasp watch` waits 40 ms and not 350 ms after the system dropped events                                                                                               | 8b37560d | unit test of `quiet`; the base has the older line, read and not run                                                           |
| Sentences of the docs about kept configs, far files and exit code 2                                                                                                   | f5170971 |                                                                                                                               |

Everything else of the 44 commits of `origin/release-0.1.11` is in the base: 19 as the same patch, the others by content. lychee settings, a rasp.toml that is a broken link, and the exclusions of Black were there already. Different on purpose: a formatter step counts only the configs that are named, not every config beside the project.

## The numbers of the checks

| Check                                                                            | State    | Result                                                                                                                                               |
| -------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| `cargo fmt --all -- --check`                                                     | 8274f3c7 | clean                                                                                                                                                |
| `python3 -m unittest discover -s eval`                                           | 8274f3c7 | 299 passed                                                                                                                                           |
| test_test_parts, test_clippy_elsewhere, test_publish_crates, test_kotlin_sources | 8274f3c7 | 9, 3, 5 and 4 passed                                                                                                                                 |
| `scripts/check-version.sh`                                                       | 8274f3c7 | passed                                                                                                                                               |
| `node --test .github/actions/app-token/*.test.cjs`                               | 8274f3c7 | 31 passed                                                                                                                                            |
| Every tool of `.github/actions/parity-tools`                                     |          | installed, Swift and Go included                                                                                                                     |
| The whole suite (12,725 tests, `CI=true`)                                        | 8274f3c7 | running. So far one real failure: `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` expects column 13, plain CSS reports 14 too |
| The nine test programs around the repairs (184 tests)                            | f5170971 | 184 passed                                                                                                                                           |
| `rasp plan`, 500 packages with one shared tsconfig.base.json, optimised          | 8274f3c7 | 0.52 to 0.85 s on a busy machine, 0.1.10 beside it 0.17 to 0.22 s. 132,000 `readlink` and 171,000 `statx` against 4,000 and 33,000                   |
