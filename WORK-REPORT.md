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

