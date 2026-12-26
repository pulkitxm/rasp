# L66: seven finished branches about single languages, on top of land-64

Branch `land-66`, made from `land-64` at f707c7a46 (report `LAND.md` on `landnotes-64`). It contains `main` at 2a970346e, the squash commit of #982. The tree of that commit is the one of 4773365a8, which was in this branch already, so the merge changes no file.

## What went in

| Branch | Commit | Report |
| --- | --- | --- |
| infra-far | 280600241 | FIXES.md on landnotes-infra-far |
| swift-far | 544592726 | FIXES.md on landnotes-swift-far |
| css-html-far | 08bb279d8 | FIXES.md on landnotes-css-html-far |
| python-far | caca27287 | FIXES.md on landnotes-python-far |
| audit-far | 7eae75889 | FIXES.md on landnotes-audit-far |
| git-states | 04650f164 | FIXES.md on landnotes-git-states |
| cfamily-far | ccb6397aa | FIXES.md on landnotes-cfamily-far |

They were merged in this order. The last merge is e3c3d78b1. Every report was read first.

## Conflicts, and how both sides stay in force

Only the merge of cfamily-far had conflicts, in the two files that the trial merge named. Both sides only add there.

- `src/tools/cfamily.rs`: the constants of both sides are there (`END_OF_OPTIONS`, `NO_INPUT`, `REMOVED_ARG` of land-64, `ALIASES_OF_A_HEADER` and `MACROS_OF_A_HEADER` of cfamily-far).
- `tests/clang_tidy_commands.rs`: the file of land-64 with the two new tests of cfamily-far. No line of land-64 is gone.

The arguments of both sides did not hold together. clang-tidy puts the `ExtraArgs` of a `.clang-tidy` file behind the `--extra-arg` of the command line, so `ExtraArgs: ['-Wunused-macros']` brought the unused macros of a header back. And when the checks came from `rasp.toml` and not from a `.clang-tidy` file, `misc-unused-alias-decls` stayed on for a header. Both are repaired in "Keep the unused macros and aliases of a header out when ExtraArgs or rasp.toml ask for them". The test that uses both sides, with a `--` in the database (land-64 removes arguments there), is `extra_args_of_the_config_do_not_bring_the_unused_macros_of_a_header_back` in `tests/clang_tidy_headers.rs`.

## Faults and fixes

Every row is a commit of its own with tests. Each of those tests that belongs to a fault was run on the sources before the repair and failed there.

| Fault | Now | Tests |
| --- | --- | --- |
| The two faults of headers above | Unused macros and aliases of a header stay out in both cases | `clang_tidy_headers`: `extra_args_of_the_config_do_not_...`, `an_alias_of_a_header_is_not_called_unused_when_the_checks_are_named_in_the_settings_of_rasp` |
| `src/fmt/template.rs`: `{{` in one comment of a script and `}}` in a later one counted as one template tag, and the whole script stayed unformatted without a word | A tag that opens in a block comment of a script does not end behind that comment | `fmt_script_comments`: `two_types_in_comments_are_not_one_template_tag`, `a_template_tag_with_a_comment_mark_beside_it_stays_a_tag` (guards against going too far) |
| `src/deadcode/mod.rs`: with several folders, JavaScript and Rust were analyzed only in the first one. `src/deadcode/discover.rs`: a `package.json` or `Cargo.toml` in a hidden folder was not found | The projects of every named folder are analyzed, each one once. Hidden folders count for JavaScript and Rust. `rasp watch` uses the same search. The guide says so | `deadcode_folders` (4 tests) |
| `crates/rasp-ci`: a byte order mark at the start of a line in the middle of a workflow was skipped without a word | It is text there, as in actionlint 1.7.12, with the same places | `workflows`: `a_byte_order_mark_is_part_of_the_text_after_the_start_of_the_file` |
| `DIVERGENCES.md` named exit code 2 for a project with `.swiftformat` | It names the warning with 0, and 2 with `--strict` | `fmt_swiftformat_project`: `the_page_names_the_exit_codes_of_a_swiftformat_project` |
| `rasp check --staged` and `rasp lint --staged` read Git LFS pointers as JSON and code; `rasp schema validate --staged` followed a staged link | Pointers are left out of `--staged`, `--changed` and `--affected` of check, lint, fmt, spell and schema, with one warning that names them. Links are not followed | `cli`: `a_scoped_run_leaves_git_lfs_pointers_out_and_names_them`, `schema_validate_follows_no_staged_link` |
| Found in the review of git-states: a file was staged, and a link then took its place on disk. `rasp fmt --staged` rewrote the file that the link points to | Such a file is left out | `cli`: `a_file_that_a_link_took_the_place_of_leads_no_staged_run_to_the_target` |
| Found in the review of infra-far: the new check of provider sources refused `-/aws`, which tflint 0.66.0 accepts, and passed `a/terraform-aws`, which it refuses | Both as in tflint | `rasp-infra` `tflint`: `a_provider_source_that_terraform_refuses_is_an_error` |

## Choices

- A run without a scope (`rasp check .`, `rasp lint .`, `rasp fmt .`) treats Git LFS pointers as before. The point named only the staged runs.
- A file counts as a pointer when it has at most 1024 bytes and starts with the version line of Git LFS, the same limit as Git LFS.
- Dead code: a JavaScript project inside another analyzed one stays with its parent, a Rust project is left out only when its workspace is analyzed already. Python manifests in hidden folders still do not make a project, as python-far decided.
- Tests of infra-far that said "the file is left out" now state the findings that are certain. They ask for more than before, so they stay as that branch has them.
