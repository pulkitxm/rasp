# land-74: the last batch before the next release

Work in progress. Base: main at ca7944cbe with train-67-2 at 0b970b23c merged into it.

## What went in

| Branch | Commit | Report |
| --- | --- | --- |
| migrate-far | 759dbfedf | WORK-REPORT.md on migrate-far |
| any-system | 698a61a31 | WORK-REPORT.md on any-system |
| watch-first-look | b9bd10316 | WORK-REPORT.md on watch-first-look |
| i18n-schema-env-far | b22057c16 | WORK-REPORT.md on i18n-schema-env-far |

## Conflicts, and how both sides stay in force

- migrate-far stands on options-honest, whose content came to train-67-2 in a newer form. The merge took only the own work of migrate-far (its first commit after options-honest up to its merge of main), so the newer form of options-honest stays. The one commit after that merge, `byte_range` in `src/python_lean.rs`, was in the train already.
- `src/migrate/eslint.rs`: an `.eslintrc` is read with the limit for deep nesting (train) and, when it is no JSON5, as YAML without its comments (migrate-far). `src/migrate/mod.rs` reads `biome.json` with the same limit, which migrate-far did not know.
- `src/engine.rs`, `relative`: a path below a folder whose name is not UTF-8 is shown short (any-system), and a path that is not below the project is shown without the long form of Windows (train).
- i18n-schema-env-far stands on options-honest too. Only its own work was taken: first its commits up to 13fb04770, then those after its merges of main. `src/hooks/git.rs`, `src/hooks/run.rs`, `src/i18n/mod.rs` and `src/i18n/check.rs` conflicted where it carried the older form of options-honest or of main; the form of the train stays there.

## Faults found in the joined code, and fixes

- `rasp init --ci github` (migrate-far) asked git for the default branch without the function `look`, so settings of the project were not turned off. It uses `look` now, and `the_git_settings_of_a_project_start_no_program` runs the command.
- The folder of the Lighthouse worker was still made in the folder that TMPDIR names, also when that is missing (any-system repaired the other places). Test: `a_temporary_folder_that_is_missing_does_not_stop_the_audit`.
- `src/i18n/splice.rs` (i18n-schema-env-far) counted all lines of a YAML catalog again for every item of a list. It goes on from the last item now. Test: `the_items_of_every_list_are_counted_from_zero`.

## Tested so far

- The 59 new or changed tests of the first three branches: 30 runs on idle and 30 runs on busy cores, no failure.
- Whole workspace at f9a3d00f7: 9271 tests. 13 tests of `swift_parity` failed because the folder of SwiftLint in the container was empty; with the tool in place they pass. `a_temporary_folder_that_is_missing_does_not_stop_the_audit` failed because its site had no page; it has one now, passes, and fails without the repair in `src/child.rs`.
- Instruction count at f9a3d00f7 against main: every command between -0.7% and +0.3%.
