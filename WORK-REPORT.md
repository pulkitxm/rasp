# land-68: eight finished branches on top of land-64 and land-66

`land-68` starts at land-64 (f707c7a46, report `LAND.md` on `landnotes-64`) and holds the finished branches below. While this work was done, main moved three times, and each time it was merged:

| main | What it is | What the merge did |
| --- | --- | --- |
| 2a970346e | #982 as one commit, byte for byte 4773365a8, which was in here already | changed no file |
| 0f7815811 | land-64 as one commit (#1007), byte for byte f707c7a46 | changed no file |
| ca7944cbe | land-66 as one commit (#1017), with a few later changes | brought its work in, without a conflict |

Against main at ca7944cbe this branch holds only its own work.

## What went in

| Branch | Commit | Merge | Report |
| --- | --- | --- | --- |
| find-far | ca64f5b02 | 14ab79520 | `FIXES.md` on `landnotes-find-far` |
| ruby-far | 6f10ca46e | 0405f7050 | `FIXES.md` on `landnotes-ruby-far` |
| shell-docker-far | f41ceb35f | 97e5338bf | `FIXES.md` on `landnotes-shell-docker-far` |
| deadcode-js-far | 039dbe6c0 | 86a8791e6 | `FIXES.md` on `landnotes-deadcode-js-far` |
| release-ready, which holds options-honest | bdbc93d45 | 03564f489 | `RELEASE.md` on `landnotes-release-ready`, `FIXES.md` on `landnotes-options-honest` |
| php-far | bc68e9da8 | 24bb0688a | `FIXES.md` on `landnotes-php-far` |
| docs-fmt-far | e0fd7bba6 | 25a9c7a97 | `FIXES.md` on `landnotes-docs-fmt-far` |
| js-fmt-far | 058c8dad6 | 870e6b8a9 | `FIXES.md` on `landnotes-js-fmt-far` |

php-far, docs-fmt-far and js-fmt-far were there without the prefix `wip-` before the last tests, so all three went in.



## Conflicts, and how both sides stay in force

| File | Why both sides changed it | Now | What proves it |
| --- | --- | --- | --- |
| `src/deadcode/js/fix.rs` | deadcode-js-far fixes only what is reported, by kind, file and name, so `ignoreIssues` and `ignoreExportsUsedInFile` hold for `--fix`. options-honest fixes only the workspace that `-W` names | One `Plan::retain`: files, exports and packages stay only when a finding with their kind, file and name is reported. Packages that `--fix` leaves alone on purpose stay by kind and file. The findings are already those of the chosen workspace | `a_finding_that_the_configuration_hides_is_not_fixed`, `deadcode_refuses_names_it_does_not_know`, and a new test with both at once, `a_fix_of_one_workspace_leaves_hidden_findings_and_the_others_alone` |
| `src/process_tree.rs` | php-far joined land-59 with an older train-ci-parts and solved the same conflict in its own way | The form of land-64: a group is killed again and again, and before each attempt rasp asks whether the number still belongs to its child. php-far has no change of its own there, as its report says | `process_tree` tests |
| `site/src/data/guides/check.ts` | The same merge in php-far had lost "or a system that refuses the threads rasp needs" | The sentence of land-64 | read beside `src/output.rs` |
| `crates/rasp-ruby/src/cops/shared/heredoc.rs`, `crates/rasp-ruby/tests/keep_code.txt`, `src/tools/rust/unconfirmed.rs` | ruby-far holds an older state of land-64's work | git took the newer form of land-64 without a conflict, compared by hand. ruby-far added nothing in these three files | the tests of land-64 for them |

docs-fmt-far and js-fmt-far merged without a conflict.

Two more places clashed without a conflict in git. The tests showed them:

| Place | The clash | Now | Tests |
| --- | --- | --- | --- |
| `rasp i18n`, `locales` in `[i18n]` (`src/i18n/check.rs`) | land-64 warns about a locale that has no file and goes on. options-honest refuses it with exit code 2. So `rasp i18n check` stopped in a project that lists a language before its first file is there, and in every Android app that names the language of `values/` in `locales` | `rasp i18n check` refuses a name that is no language, and a list of which no locale has a file. It warns about a real language without a file, as long as others were checked. `translate`, `extract` and MCP, which print no warning, still refuse. None of them refuses the one language that can be that of files without a language in their name | `a_configured_locale_without_a_file_is_named` of land-64 and `values_that_name_nothing_are_refused` of options-honest, both unchanged, and the new `a_locale_without_a_file_is_told_from_a_name_that_is_none` |
| `rasp loc --types NotALanguage` (`src/loc/mod.rs`) | options-honest refuses an unknown language with exit code 2. `filters_match_tokei` expected the empty table that tokei prints. The session of options-honest had no tokei, so the test passed there without checking anything | The refusal stays, as its report names it: a typing mistake must not look like a project without code. The test now runs tokei and rasp for an unknown name alone and beside a known one, and checks that rasp ends with 2, prints no table and names the language. The guide of `rasp loc` names the difference | `filters_match_tokei`, `options_that_name_nothing_are_refused` |

**Please look at the second row:** it is the only existing expectation that changed.

## Faults found in the review, and their repair

1. `src/deadcode/js/fix.rs`: where `deadcode --fix` adds `export {};` so that a file stays a module, it wrote `\n` into files with `\r\n` line ends. Test: `the_added_export_has_the_line_ends_of_the_file`.
2. `tests/honest_options.rs`: two tests, `the_doctor_refuses_rules_it_does_not_know` and `a_pack_rule_without_a_level_is_shown_as_the_error_it_is`, fail wherever `CI=true` is set, as on GitHub, because `rasp doctor` asks for its lock file there. The helper now removes `CI`, like the helpers of the other doctor tests. No assertion changed.
3. `crates/rasp-oxc-formatter-markdown/src/context.rs`: a new function of docs-fmt-far stood between a function and its description. It moved below. No behaviour changed.
4. `src/python_lean.rs`: options-honest calls `python::byte_range` for `rasp fmt --range-start`, and the build without Python (`--no-default-features`) did not have it, so it did not compile. The job "Format and lint" of CI builds it. It has the function now, and the 1112 tests of that build pass.
5. `tests/honest_options.rs` named a file `.env.prodction`, which the job "Spelling" refuses. It is `.env.nowhere` now; the test asks the same.
6. The two clashes above.

Faults 2, 4 and 5 were in release-ready and would each have stopped CI.

The guide of `rasp files` said that every flag of fd is there. It now says "every fd flag except `--gen-completions`", and so does the summary of the page in `site/src/data/seo.ts`. A new entry, "Flags of fd that are missing", names it. The test `the_guide_names_every_flag_of_fd_that_is_missing` in `tests/files_parity.rs` reads the flags out of `fd --help` and out of the completion script of fd, which also holds the hidden ones: 80 in the help and 10 more that only the script names. It asks `rasp files` for each and compares the refused ones with those that the guide names. `--gen-completions` is the only one. The test fails with the old text.

Looked at closely and left as it is: `rasp-ignore rule:` with a colon silences nothing (options-honest wants it so); the choice of the mago config for a nested package; the pattern for PHP constants named `SELF` and `PARENT`; the pattern matching of knip's ignore lists; a file that cannot be read is named once and not again when `--fix` builds the graph a second time; `export { a } from './b'` is reported and not removed.

## land-66, and python-far in it

land-66 was finished at 6929a38bb while this work was done. The trial merge in a scratch worktree had **no conflict**. Nine files are changed by both sides, and git joined them all: `DIVERGENCES.md`, the guides of `check`, `deadcode` and `fmt`, `src/cli.rs`, `src/deadcode/mod.rs`, `src/keep.rs`, `src/schema/mod.rs`, `src/skipped.rs`.

- `src/deadcode/mod.rs` is the one that needed reading. land-66 analyzes the JavaScript, Rust and Python projects of every named folder, each once. This branch refuses names in `--include`, `--exclude`, `--fix-type` and `-W` that do not exist. They fit: a workspace counts as known when one of the projects has it, so `rasp deadcode a b -W one` works when only `b` has it. What `--fix` keeps is decided for each project beside its own root.
- `src/cli.rs`: land-66 leaves Git LFS pointers out of staged runs, this branch changes ranges and switches. They touch other functions.

The merged tree passed `cargo fmt --check`, `cargo check --all-targets` and 1843 tests: all of the binary, and 28 test files of the shared areas (dead code, options, formatting, i18n, `cli`, schema, clang-tidy). main took land-66 in the same hour, so this merge is now part of the branch, and the whole suite ran on it.

## What was tested

All in a Linux container with 4 cores, with the tools of `.github/actions/parity-tools` in the versions that it names, the managed tools installed first, and `CI=true` as on GitHub.

| Check | Result |
| --- | --- |
FULL
| The same suite before main took land-66, at 38a837a37 | 9083 run, 9083 pass |
| Test names of land-64, main, land-66 and all eight branches against this one | none is gone: 10,972 here, 10,845 in main. No test got `#[ignore]`, 14 before and after |
| Every test that one of the reports names | is there and passes |
| The new and changed tests, 140 of them, 30 times on idle cores | 4200 of 4200 pass |
| The same 140, 30 times on busy cores (8 at a time beside 3 busy loops and a release build, load 16 to 23) | 4200 of 4200 pass |
HONEST
| `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, the two clippy commands of CI | clean, on the last commit |
ELSE
| `cargo nextest run --locked --no-default-features --bin rasp` | LEAN |
| Instruction count, `scripts/bench.py count --limit 3`, both sides built as in the job "No command gets slower", each in an empty target folder | COUNT |
| Site build with Node 24 | 262 pages |
DOCS
| `python3 -m unittest discover -s eval`, `test_test_parts.py`, `test_clippy_elsewhere.py`, `test_licenses.py`, `licenses.py --check`, `check-version.sh`, the tests of `app-token`, actionlint on the workflows, typos | all pass |
| `rasp check --deny-warnings`, `rasp --deny-warnings` and `rasp fmt --check` on this repository, `rasp schema` against `schema/rasp.schema.json` | clean, the same |
| `scripts/test-install-sh.sh` with sh, bash, zsh and fish, as a user that is not root | 83 of 83 |
| `tests/install_ps1.rs` with PowerShell 7.4.6 | passes, part of the runs above |
| As a user that is not root: `honest_files.rs`, every test file that takes a permission away, all of `rasp-write`, `rasp-ci` and `rasp-infra`, 55 test programs with the binaries of 38a837a37 | 1426 run, 1425 pass, and the last one passes in a second run, see below |

## Every test that failed, and why

| Test | Why |
| --- | --- |
| `i18n::a_configured_locale_without_a_file_is_named` | The clash between land-64 and options-honest. Repaired, see above |
| `loc_parity::filters_match_tokei` | The clash between the parity with tokei and options-honest. Decided and documented, see above |
| `honest_options::the_doctor_refuses_rules_it_does_not_know`, `honest_options::a_pack_rule_without_a_level_is_shown_as_the_error_it_is` | They failed with `CI=true`. Repaired, see above |
| `linked::a_disk_with_little_room_leaves_the_old_or_the_new_text`, only as a user that is not root | With `CI=true` the test insists on mounting a small disk with `sudo`, and my new user had no `sudo`. With it, as on the machines of GitHub, all 15 tests of the file pass |
| `the_guide_names_every_flag_of_fd_that_is_missing`, `the_added_export_has_the_line_ends_of_the_file` | Only while I wrote them, and once more on purpose with the repair taken out |

No test failed by chance in any run.

## Choices

- `rasp loc --types` with an unknown name: the refusal of options-honest wins over the empty table of tokei, see above.
- A locale without a file: a real language is a warning in `rasp i18n check`, any other name an error, see above. rasp knows a language by the list that it uses to find locale files, so a rare language that is not in that list and has no file yet is an error that names the locale and the files that were found.
- The tools of the container were repaired, not the tests: `dnf` starts with the system Python through a small script outside of the repository, Docker was started by hand for swift-format, RuboCop came from a fresh Ruby 3.4.10.

## What could not be tested

- macOS and Windows themselves. Their code is linted for all targets, and the C code in it is replaced by a stand-in. On Windows, the repair of the line ends is the same code, and the new tests use no path separator and no permission.
- The tests marked `#[ignore]`, which need Chrome, a live index or hours, as before.
- `cargo package` and the install scripts in the containers of other systems. `install.sh`, `install.ps1`, `scripts/` and `packaging/` are byte for byte those of release-ready, whose report covers them.
- The own tests of `rasp-oxc-config`, `rasp-oxc-language-server`, `rasp-oxc-linter` and `rasp-oxlint` do not compile, because these crates are kept without their development dependencies. That is so in main too, and CI leaves them out.
