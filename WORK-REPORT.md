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
| hostile-project: every script was scanned for its nesting before the lint, and each printed name was copied once more. `lint warm` needed 3.3% more instructions than `main`, over the limit of 3%, and `python lint warm` 2.9% | The scan runs only where a quick count says that the script can be too deep, and the report copies less. `lint warm` now needs 0.6% less than `main`, `python lint warm` 0.8% less. The commit is the one of land-67 (40322a0ce), taken over as it is, so that both batches hold the same lines | `fmt::depth`: `a_script_is_never_deeper_than_its_estimate`, `a_script_deeper_than_the_limit_is_found` |
| The pages of lint, watch, lsp and mcp did not say that linting can run code of the project, and the page of config migrate did not name a computed Prettier config | One sentence on each | site build |
| js-lint-far: a new function stood between `has_trailing_comma` and its description | The description is back above its function | none, no behaviour |
| hostile-project: a test held misspelled words in one piece, so the spelling job of CI would have failed | The words are written in parts, the file that the test writes is the same | `typos` |

## The three other batches

land-66 at 6929a38bb, wip-land-67 at 40322a0ce and wip-land-68 at 77e5decb1 were merged on top of this branch, each alone and then all three one after the other in a scratch worktree. `WORK-REPORT.md` conflicts every time and goes out anyway. The first of them already holds #1007, so its files that this branch does not touch no longer conflict.

Conflicts with this branch:

| Batch | File | How both sides stay in force |
| --- | --- | --- |
| land-66 | none | |
| land-67 | `DIVERGENCES.md` | Two new sections in one place. Keep all of them: "`lint --fix` leaves out repairs", "rules of `jsPlugins` do not run" and "a template of `htm`" of this branch, and "an unknown output format ends with exit code 2" of land-67 |
| land-68 | `src/tools/golang.rs`, `go_binary` | go-far makes `RASP_GO` absolute, so that it also works in the folder of another module, and land-68 reads the variable through `crate::variables::path`. Both: `if let Some(path) = crate::variables::path("RASP_GO") {` followed by the two lines of this branch, `let is_name = ..` and `return Some(if is_name { path } else { from_here(path) });` |
| land-68 | `tests/fmt_php.rs` | Both sides add a test at the end. Keep both |

land-67 holds hostile-project as well, at the same commit, so nothing is there twice. `src/fmt/depth.rs`, `src/output.rs` and `src/style.rs` have the same lines on both sides.

Conflicts of the three batches with each other, seen on the way:

| Batches | File | How both sides stay in force |
| --- | --- | --- |
| 66 and 67 | `src/hooks/run.rs`, `spawn` | The signature of land-66 with `script`, the two constants of land-67, and `script.len()` in place of `prepared.script.len()` in the check of land-67 |
| 67 and 68 | `src/cli.rs`, `lint_format` | The form of land-67, with `crate::variables::is_on("GITHUB_ACTIONS")` of land-68 |
| 67 and 68 | `src/i18n/mod.rs`, `run_check` | `check::report(.., true)` of land-68 |
| 67 and 68 | `src/tools/php.rs`, `corrected` | The loop of land-68, which knows the code of each problem, with the pair `(usize, Vec<Edit>)` of land-67 |
| 67 and 68 | `site/src/data/guides/check.ts` | The text of land-67 about `fixesApplied` |
| 66 and 68 | `crates/rasp-oxc-linter/src/lib.rs`, `crates/rasp-oxc-linter/src/service/mod.rs` | The longer list of names, with `leave_files_with` |

The tree with all three batches, resolved this way, compiles with all its targets.

