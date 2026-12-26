# land-69: six finished branches, on top of land-64

Branch `land-69`, made from `train-64` at 013549caa. Pull request 1007 landed during the work as 0f7815811. Its tree is byte for byte the tree of 013549caa, so `main` was merged with the content of this branch kept (`-s ours`), and that merge changes no file.

## What went in, in this order

| Branch | Commit | Report |
| --- | --- | --- |
| hostile-project | 2fa5f84b8 | FIXES.md on landnotes-hostile-project |
| fmt-far | 355e95987 | FIXES.md on landnotes-fmt-far |
| js-fmt-far | 058c8dad6 | FIXES.md on landnotes-js-fmt-far |
| js-lint-far | 053bf7a33 | FIXES.md on landnotes-js-lint-far |
| go-far | 055cde767 | FIXES.md on landnotes-go-far |
| sql-far | 66727f156 | FIXES.md on landnotes-sql-far |

## Conflicts, and how both sides stay in force

Only one real conflict was left, in `src/fmt/mod.rs` with fmt-far. js-fmt-far stands on `main` at 2a970346e since the trial merge, so the six conflicts that the trial had with it did not come back.

- `src/fmt/mod.rs`, the choice of the formatter by language: the base leaves pages of a CMS as they are when the result would read as one, and fmt-far keeps the exports in the front matter of an Astro page whole. Both arms are there, the one for Astro first. The check for a CMS page only looks at HTML and XHTML, so an Astro page loses nothing. Tests: `tests/fmt_astro_exports.rs` and the tests of `server_tags`.
- fmt-far holds an older state of #982 in `crates/rasp-oxlint/src/walk.rs`, `crates/rasp-write/src/free.rs`, `src/watch/mod.rs`, `tests/few_open_files.rs`, `tests/process_numbers.rs`, `tests/watch/main.rs` and `tests/watch/unseen_states.rs`. Its own four commits touch none of them. git took the newer form of the base, compared file by file.
- Sixteen more files were changed by two sides without a conflict (among them `src/cli.rs`, `src/engine.rs`, `src/engine/walk.rs`, `src/output.rs`, `src/tools/rubocop.rs`, `src/i18n/mod.rs`, `src/workspaces/new.rs`). A script looked for every line that a side added and that is not in the result, and each of these files was read.

## Faults and fixes

| Fault | Now | Test |
| --- | --- | --- |
| `glossary-file` in `[i18n.translate]` could name a file outside of the project, by `../`, by an absolute path or through a link, and its text went to the agent | `rasp i18n translate` stops with exit code 2, names the setting and the project, and reads nothing. A folder of a repository may still name a file elsewhere in the same repository. The page of i18n says so | `hostile_project`: `a_glossary_outside_of_the_project_reaches_no_agent` |
| hostile-project went further than its fault: `refuse_outside`, which guards `output` and `baseline` of `[audit.web]` and `catalog` of `[i18n.extract]`, compared an absolute path as it was written. On macOS, where `/tmp` and `/var` are links, an absolute path into the project was refused | Both checks follow the links of the path before they compare | `hostile_project`: `a_path_of_the_config_writes_nothing_outside_of_the_project` (new part) |
| js-fmt-far: `tabIndex` and other names that Prettier knows kept their case in an HTML template of JavaScript | They print in lowercase, as Prettier does: attributes and elements, not unknown names, not custom elements, not inside of `svg`. Templates of `htm` keep their case, because `autoFocus` is a property of React there and `autofocus` is not; `DIVERGENCES.md` says so | `fmt_js_layout`: `known_names_in_an_html_template_are_lowercase` (output of Prettier), `an_htm_template_keeps_the_case_of_its_properties` |
| Made by the first form of the fix above, and found by `honest_fmt`: `<\/SCRIPT>` in a template inside of a `<script>` became `</script>`, which ends the script around it. rasp noticed it and left the file as it was | It becomes `<\/script>`, as with Prettier | `fmt_js_layout`: `a_script_end_that_gets_lowercase_in_a_template_stays_escaped`, `honest_fmt`: `code_that_is_only_shown_is_not_a_block_of_the_file` |
| The pages of lint, watch, lsp and mcp did not say that linting can run code of the project, and the page of config migrate did not name a computed Prettier config | One sentence on each | site build |
| js-lint-far: a new function stood between `has_trailing_comma` and its description | The description is back above its function | none, no behaviour |
| hostile-project: a test held misspelled words in one piece, so the spelling job of CI would have failed | The words are written in parts, the file that the test writes is the same | `typos` |

## The three other batches

Each was merged on top of this branch, one after the other, in a scratch worktree: wip-land-66 at 834614d74, wip-land-67 at 7c5e0a706, wip-land-68 at c3b1715e7. `WORK-REPORT.md` conflicts every time and goes out anyway. TODO

| Batch | File | How both sides stay in force |
| --- | --- | --- |
| land-66 | `src/fmt/mod.rs` | land-66 changes nothing in the arm of this branch for Astro (`astro_exports::keep_whole`); it only does not have it. Keep the arm, in front of `oxc::Language::Html(_)` |
| land-66 | `src/tools/cfamily.rs`, `tests/clang_tidy_commands.rs` | This branch does not touch them. They conflict only because land-66 does not hold #1007 yet: keep what is in `main` and add the two constants and the test of land-66 |
| land-67 | `DIVERGENCES.md` | The paragraph about `.swiftformat`: the text of land-66, which names the exit codes and has a test. The sections about JavaScript: keep all, those of this branch (`lint --fix`, `jsPlugins`, `htm`) and "Lint: an unknown output format" of land-67 |
| land-67 | `site/src/data/guides/check.ts`, `src/agents/commands.rs`, `tests/agents.rs`, `src/fmt/mod.rs`, `tests/lint_fix_report.rs` | Not touched by this branch in these places. They come from #1007 and land-66; the text of land-67 about `fixesApplied` is the newer one |
| land-68 | `src/tools/golang.rs` | go-far makes `RASP_GO` absolute, so that it also works in the folder of a module, and land-68 reads the variable through `crate::variables::path`. Both: `if let Some(path) = crate::variables::path("RASP_GO") { let is_name = path.components().count() < 2; return Some(if is_name { path } else { from_here(path) }); }` |
| land-68 | `tests/fmt_php.rs` | Both sides add a test at the end. Keep both |
| land-68 | `src/cli.rs`, `src/i18n/mod.rs`, `src/tools/php.rs`, `site/src/data/guides/check.ts`, `crates/rasp-oxc-linter/src/lib.rs`, `crates/rasp-oxc-linter/src/service/mod.rs` | land-68 against land-66 and land-67, not against this branch. `lint_format`: the form of land-67 with `crate::variables::is_on("GITHUB_ACTIONS")`. `run_check`: `check::report(.., true)` of land-68. `corrected`: the loop of land-68 with the pair `(usize, Vec<Edit>)` of land-67. The lists of names: the longer one |

