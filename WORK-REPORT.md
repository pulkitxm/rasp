# land-75: the last old branches and the way from 0.1.6

Base: main 9266c924f, which holds train-68 as one commit, with the files of train-68 at f3e0a3d1d. The work began on train-69 at 5ee8a9d10, which main holds since 6d9502287.

## What went in

| Branch             | Commit of its FIX READY line             | Merge                      |
| ------------------ | ---------------------------------------- | -------------------------- |
| upgrade-path       | ecdc35fd8b6a219db017d5e5b71b6b40c0ca5e2b | no conflict                |
| embedded-scripts   | ab3fdebcc6778dacfb5845b63d6f372297276ff8 | 763b55b27, one conflict    |
| shell-native       | 9eb04eca528f4fe92ff1307fe92cd14032392b29 | bbe67fbad, one conflict    |
| infra-rest         | e163a4c0a8601139af2c55e316663472ed4d7da5 | 42eef49ad, four conflicts  |
| channels-rehearsal | 9b99504490aa74113fe2300513cfb9cad49e8ddd | 88d70e712, no conflict     |
| docs-match         | decd2ce957b853f9bae6d1de68be020c27e42660 | 45183ce17, eight conflicts |
| deadcode-speed     | 8bf4feebdd9823590158c297c15c71ac7773d0c9 | 64261570a, one conflict    |

channels-rehearsal and deadcode-speed start from land-68. So land-68 went in before them, first as it stands in the joined branches (6c1f76806, merge 3b0b632a3, two conflicts), then its landing form `train-68` at 6cda195f1 (merge 6c2b9cf0e). That merge took only what train-68 has beyond 6c1f76806 and had no conflict. train-68 took deadcode-speed in as well, so its newer state 0b0a212e4 (merge 574ad92cd) changed no file here. The last one, f3e0a3d1d, brings `scripts/coverage-files.sh` for the coverage job, without a conflict. Main holds all of train-68 since 9266c924f.

## Conflicts and how both sides stay in force

- embedded-scripts, `site/src/data/guides/lint.ts`: train-69 describes `fixesApplied` and `filesFixed` in the same paragraph in which embedded-scripts says that warnings of ShellCheck stay warnings in a script inside of another file. Both sentences stand.
- shell-native, `_typos.toml`: both sides add folders to `extend-exclude`. The list holds all of them.
- shell-native and upgrade-path: upgrade-path promises that a variable for a tool that is built in now is named as one without effect. shell-native built shfmt in and did not name `RASP_SHFMT`. It is named now, tested by `a_variable_for_a_formatter_that_is_built_in_is_named` in `tests/infra_lint.rs`.
- infra-rest, `src/config.rs`: `name_the_way_out` of upgrade-path and `homes` of infra-rest are both there.
- infra-rest, `src/pipeline/mod.rs`: the key of a lint step holds the settings of npm around the project (embedded-scripts) and the state of the older Protocol Buffers files (infra-rest).
- infra-rest, `src/tools/mod.rs`: the scripts in other files and the wanted Terraform rules each have their arm, and both fixers count what they repaired through the same function.
- infra-rest and the rule about git: every call of git in `src/tools/proto_base.rs` takes the settings of `runs_nothing` in `src/hooks/git.rs`, which `look` uses too. A repository whose filter has a name that git cannot be told to leave out stops the comparison with exit code 2. Test: `a_program_that_git_cannot_be_kept_from_stops_the_comparison` in `tests/proto_breaking.rs`.
- infra-rest and the table of what can be turned off: `terraform` is a name of its own there. Test: `the_names_of_the_terraform_tools_turn_off_what_the_page_says` in `tests/terraform_modules.rs`.
- land-68, `src/tools/shell.rs` and `languages.astro`: a file that starts another language is left out by the lint and by the built in layout, and the page says both.
- docs-match: shfmt, Terraform and the tests of `rasp files`. The pages say both that shell is formatted by the built in port and what docs-match corrected: the last line with the count in a terminal, mago without `--fix` in the list of shared limits, the text of a task that is incomplete. The sample with the official Terraform tools turns `terraform` off as well and needs no `skip_plugins`, because a tool that is off reads no settings. This was tried with a `buf.yaml` and a `.tflint.hcl` that do not parse. Both tests about the help of `rasp files` stay.
- docs-match, `THIRD-PARTY-LICENSES.txt` and clippy: the notice about buf names `buf breaking` too, and two places in tests and code are written as clippy asks.
- docs-match and deadcode-speed, `src/deadcode/js/mod.rs`: deadcode-speed looks up the workspace of a file by its folders, docs-match leaves out the files of a workspace that `ignoreWorkspaces` names. The loop does both. Tests: `a_file_belongs_to_the_deepest_package_around_it` and `deadcode_leaves_out_the_files_of_an_ignored_workspace` in `tests/flag_effects.rs`.

## Faults found and repaired

1. SQL without a dialect. `UNION DISTINCT` was already withheld on the base (AM02). A sweep over 26 statements found one more repair that not every dialect reads: AL01 wrote `FROM t AS x`, which Oracle refuses for a table. It is withheld when no dialect is set. Test: `a_fix_without_a_dialect_writes_only_what_every_dialect_reads` in `tests/sql_dialects.rs`.
2. A file with a NUL byte was called "not UTF-8 text". The message says now that it contains a NUL byte. UTF-16 without a mark is still called no UTF-8 text. Tests: `a_file_with_a_nul_byte_is_not_called_another_encoding` in `tests/honest_lint.rs` and `only_utf16_is_called_no_utf8_text_when_a_file_has_nul_bytes` in `src/engine.rs`.
3. `dart = "off"` and the other names that turn a tool off stood only in messages. The page about the configuration has a table of all of them, and the page about languages names the templaters `raw` and `placeholder`. Test: `the_configuration_page_shows_how_to_turn_every_tool_off` in `src/rules.rs`.
4. `rasp lint` waited forever when `.npmrc` or `pnpm-workspace.yaml` was a named pipe (from embedded-scripts). Only a regular file is read. Test: `a_pipe_in_the_place_of_the_npm_settings_holds_nothing_up` in `tests/lint_scripts_in_other_files.rs`.
5. The hint of upgrade-path about a folder with a broken `rasp.toml` named a pattern that does not match folders such as `app/[slug]`. The name is escaped. Test: `the_way_to_leave_a_folder_out_works_for_a_name_with_brackets` in `tests/per_file_config.rs`.
6. The layout and the lint of a shell file did not always agree on the kind of shell. ShellCheck follows the comment `# shellcheck shell=`, then the first line, then the ending of the file, and knows `ksh`. The port of shfmt follows the ending, then the first line, and knows neither the comment nor `ksh`, so `#!/bin/sh` with `# shellcheck shell=bash` and an array was clean for the lint and refused by the layout. When a script does not parse as the shell that shfmt picks, it is read once more as the one that ShellCheck picks. A script that shfmt accepts is formatted as before, and a dialect in the options or in `.editorconfig` always counts. Tests: `a_script_is_read_as_the_shell_that_it_names_when_the_usual_one_refuses_it` in `crates/rasp-shell/tests/format.rs` and `a_script_that_shellcheck_can_read_can_be_formatted` in `tests/shell_parity.rs`, which goes through every ending, first line and comment.
7. With few open files a RuboCop run failed with "Too many open files (os error 24)", because the script that rasp gives to RuboCop was written without waiting for a free file. The tests for this case ran shfmt before, which starts no program any more, so they would have proved nothing. They run RuboCop now and found it. Tests: `every_program_starts_when_few_files_may_be_open` and `long_files_are_copied_for_a_formatter_when_few_files_may_be_open` in `tests/few_open_files.rs`.

ShellCheck itself does not know `mksh` and says so with SC1008. That is its own answer on main too, and it stays.

## 0.1.6 against this branch on 54 public projects

34 Go modules, 10 npm packages and 10 Python packages, each with `check`, `lint`, `fmt --check`, `spell` and `deadcode`, the published program of 0.1.6 against the build of this branch.

- `check` and `spell`: the same exit code in all 54.
- `lint`: 13 projects were green with 0.1.6, and all 13 stay green. One more is green now (go-chi, a link to the root of a website is a note and no longer an error).
- The new checks of scripts in other files give 125 warnings and 2 errors. Both errors are in `package.json` of rxjs, `exit -1` in a script that npm runs with `sh`. That is a real fault: dash refuses that number.
- Exit code 2 instead of 1 in four projects for `lint` or `deadcode` or both, and in two for `fmt`: they hold files that no tool can read (a picture called `fake.js`, `Cargo.toml` files with an error, Python 2, HTML with the code of a template in caddy), or fzf asks RuboCop for the plugin `rubocop-minitest`, which is not installed. rasp names them instead of passing over them. This comes from the base and from upgrade-path, not from the scripts in other files.
- Nothing is started for scripts that hold only simple commands or for a project without such files (`simple_commands_need_no_shellcheck`), and a machine without a network gives a warning and exit code 0 (`a_machine_without_a_network_gets_a_warning_and_no_failure`), both in `tests/lint_scripts_in_other_files.rs`.

## Tests that changed their tool

The tests about outside formatters (time, memory, a program that dies, a file that changes meanwhile) used a fake shfmt. shfmt is built in now, and the joined branches build in google-java-format and ktlint too, so these tests use a fake RuboCop, in `tests/support/fake_formatter.rs`. None was dropped. Names that are gone:

- `a_batched_java_format_past_the_time_limit_fails_its_files` is `a_batched_format_past_the_time_limit_fails_its_files` and goes through google-java-format and RuboCop.
- `shell_and_java_formatter_settings_reach_shfmt_and_google_java_format` is `shell_and_java_formatter_settings_reach_their_formatters` (shell-native).
- `a_batch_that_fails_is_split_until_the_file_is_found` and `a_shfmt_that_stops_on_the_second_try_is_a_failure` tested only the call of shfmt, which is gone.

## Every test that failed, and why

- `fmt_stable` (4 tests) and `few_open_files` (2 tests) after the change to RuboCop: the first printed text with another meaning, which rasp refuses for Ruby, so the fake prints text that is no program. The second was fault 7.
- `the_configuration_page_shows_how_to_turn_every_tool_off` after infra-rest: the page did not name `terraform`. It does now.
- `cancelling_a_format_ends_the_tool_it_started` in `tests/lsp.rs`, once in 10 rounds on busy cores: opening the file starts the lint too, which runs the same fake RuboCop. When it came second, the test waited for the wrong process. Only the call that formats writes its number now.
- `daemon` (32 tests) and `terraform_own` (30 tests) as another user: they write to `target/tmp`, and that folder or the one below it belonged to root from the runs before. All pass once it is open. The tests are not at fault.
- One test file of the site, `tooling/audit.test.mjs`: it starts WebKit and Firefox, and this container has only Chromium. With its own switch `AUDIT_ENGINES=chromium` all 220 tests pass.

## What was tested

On the final code unless a line says otherwise. It holds train-68 at f3e0a3d1d.

- New and changed tests against train-68: 224. 30 rounds on busy cores (release builds, clippy and the instruction count beside them, load 11 to 24), and 30 rounds on idle cores, two tests at a time. No test failed in any of the 60.
- The whole workspace with the parity tools, as CI runs it: 9,656 tests run, 9,656 passed, 13 skipped, which are the ignored ones of main. The fuzz tests that run alone: 22 passed. There are no doc tests.
- `cargo nextest run --locked --no-default-features --bin rasp`: 1,148 tests run, 1,148 passed.
- `tests/hostile_project.rs`, `honest_files.rs` and `honest_options.rs`: 71 passed without `CI`, 71 passed with `CI=true` and `GITHUB_ACTIONS=true`.
- As a user that is not root: 106 test programs, among them every one whose tests take a permission away (`honest_files`, `hostile_trees`, `hard_links`, `audit_fix`, `daemon`, `hooks`, `buf_folders`, `linked`, `replace`, `writers`, `proto_breaking`, `terraform_unused_locals`, `terraform_own` and the unit tests of rasp). All passed.
- `cargo fmt --all --check`, the three clippy calls of CI and `cargo clippy --all-targets`, `scripts/clippy-elsewhere.py` for Windows and macOS, `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean. The last one needs a compiler for C that this container has not, so it ran with the stand in that `clippy-elsewhere.py` uses.
- `rasp --deny-warnings` and `rasp fmt --check` on the repository, typos 1.53.0, `scripts/licenses.py --check`, `scripts/check-version.sh`, the tests of `eval` and of the scripts: clean. `rasp fmt --check` had found three pages of this branch, and typos the `-ot` of the shell port and a cut off word in a test. All are repaired.
- `cargo package --workspace` without the build of each package: every crate is packed, and no file is missing that the code includes.
- The site: `npm run build` passes, `npm test` passes with Chromium (220 tests).
- The guarantee about programs of a hostile repository: without the line `runs_nothing` in `src/tools/proto_base.rs`, `a_program_that_git_cannot_be_kept_from_stops_the_comparison` fails and the other 27 tests of that file pass.
- The shell port with 34 files that are nested up to 100,000 levels deep or hold a million words, lines or signs: no crash, none took longer than 0.5 seconds, and what is too deep is refused with the reason.
- Names of tests: none of main, train-68 and the branches that went in is missing, but for the four above.

What could not be tested: macOS and Windows (only compiled and linted), WebKit and Firefox for the site, the build of every package from its archive.

## What did not go in

- fmt-settled: its report was at 833 of 1195 projects when the four hours were over, without a line FIX READY. A trial merge of its state 382c907f1 conflicts in `src/strict.rs` alone (see land-73: one sentence for the way out, in one constant). Its test `a_check_that_could_not_read_a_file_tells_how_to_leave_it_out` in `tests/fmt_unchecked.rs` must then expect that sentence. It also changes `REPORT.md`, which should stay as the base has it.
- open-pr-proof (wip at 97e324df3): it stands on the session joined and holds its commits, so it can only land after or with that stack. It has no report yet.

## Speed

`scripts/bench.py count`, built as in the job "No command gets slower", train-68 at 0b0a212e4 against this branch at 574ad92cd. Later commits change only this report. The numbers are those without `GITHUB_ACTIONS`. Exit code 0 both times.

| Command          | Base        | This branch | without `GITHUB_ACTIONS` | with `GITHUB_ACTIONS=true` |
| ---------------- | ----------- | ----------- | ------------------------ | -------------------------- |
| start            | 2,149,619   | 2,144,495   | -0.2%                    | -0.2%                      |
| check cold       | 36,847,295  | 36,844,043  | 0.0%                     | 0.0%                       |
| check warm       | 17,568,721  | 17,559,131  | -0.1%                    | 0.0%                       |
| fmt cold         | 361,108,650 | 361,376,735 | +0.1%                    | +0.1%                      |
| fmt warm         | 32,913,820  | 33,205,557  | +0.9%                    | +0.8%                      |
| fmt rust         | 33,518,000  | 33,517,408  | 0.0%                     | 0.0%                       |
| lint cold        | 174,246,147 | 175,159,600 | +0.5%                    | +0.5%                      |
| lint warm        | 57,379,638  | 58,384,320  | +1.8%                    | -0.7%                      |
| spell cold       | 309,365,716 | 309,335,492 | 0.0%                     | 0.0%                       |
| spell warm       | 209,046,711 | 209,029,667 | 0.0%                     | 0.0%                       |
| grep             | 12,146,230  | 12,139,861  | -0.1%                    | -0.1%                      |
| files            | 14,335,351  | 14,383,917  | +0.3%                    | +0.1%                      |
| loc              | 22,262,136  | 22,264,493  | 0.0%                     | 0.0%                       |
| lint             | 151,769,604 | 152,588,291 | +0.5%                    | +0.5%                      |
| lint one         | 4,356,761   | 4,354,760   | 0.0%                     | 0.0%                       |
| long line        | 158,705,591 | 158,705,952 | 0.0%                     | 0.0%                       |
| python lint cold | 574,951,386 | 575,691,543 | +0.1%                    | +0.1%                      |
| python lint warm | 20,318,528  | 20,317,322  | 0.0%                     | 0.0%                       |
| python fmt cold  | 706,458,896 | 706,530,062 | 0.0%                     | 0.0%                       |
| python fmt warm  | 15,554,599  | 15,652,007  | +0.6%                    | +0.6%                      |
| deadcode js      | 110,649,213 | 110,668,811 | 0.0%                     | 0.0%                       |
| deadcode python  | 112,305,575 | 112,299,570 | 0.0%                     | 0.0%                       |
| audit web        | 16,001,797  | 15,997,290  | 0.0%                     | 0.0%                       |
| i18n check       | 92,447,430  | 92,446,585  | 0.0%                     | 0.0%                       |
| schema check     | 31,331,748  | 31,357,386  | +0.1%                    | +0.1%                      |
| run warm         | 45,781,902  | 45,772,394  | 0.0%                     | 0.0%                       |
| plan             | 45,682,217  | 45,680,554  | 0.0%                     | 0.0%                       |
| ci import        | 58,468,227  | 58,465,999  | 0.0%                     | 0.0%                       |
| doctor           | 49,615,794  | 49,627,873  | 0.0%                     | 0.0%                       |
| watch            | 354,819,726 | 355,268,943 | +0.1%                    | +1.1%                      |
| binary bytes     | 164,262,040 | 166,018,872 | +1.1%                    | +1.1%                      |

Three values reach 1%:

- The size of the program, 1.76 MB more. The port of shfmt, the Terraform rules, `buf breaking` and the readers of scripts in other files are new code in it. Nothing to repair.
- `lint warm` at +1.8%. The base alone moves between 57.4 and 58.1 million from one run to the next, this branch stood at 58.4 each time. Three more runs gave +0.5%, +0.5% and +1.8%, and the run with `GITHUB_ACTIONS=true` -0.7%. The change is +0.5%, the look for scripts in other files, and the rest is that jump of the base. deadcode-speed describes the same jump.
- `watch` with `GITHUB_ACTIONS=true` at +1.1%. `watch` needs between 354 and 399 million for the same program, depending on how busy the machine is. Four more pairs gave +0.8%, +0.6%, +0.8% and +0.8%. It runs `lint` and `fmt`, which need 0.5% and 0.8% more.

## The other batches, merged on trial

Each was merged into this branch in a scratch tree on 2026-12-27, the last time at 03:23 UTC with the states named here. `WORK-REPORT.md` conflicts everywhere and is left out below. A file that is not named merges by itself.

### land-68 (train-68)

It is part of this branch, with deadcode-speed. No conflict is left.

### land-65 (wip-land-65 at 2267d77ad)

- `crates/rasp-oxlint/src/walk.rs`, `src/engine/walk.rs`, `src/survey.rs`, `src/deadcode/js/mod.rs` (walks), `src/deadcode/js/fix.rs`, `src/tools/php.rs`: land-65 replaces the crate `ignore` by the one in rasp-grep and reads files through `rasp_write`, which names what cannot be read. Take its readers everywhere. From this side keep what is done with the files: the list of tsconfig files, `is_ignored` for workspaces, the refusal of a walk that lacks memory or files.
- `crates/rasp-write/src/{lib,spare,workers}.rs`, `crates/rasp-ruff/src/discover.rs`, `src/child.rs`, `tests/refused_threads.rs`: land-65 starts fewer threads where memory is short. Take its side, and the exports of both.
- `src/fmt/mod.rs`: keep `settle_once` for tools that settle by themselves and `note_replaced`, and run `external_caches` within `on_large_stacks`. `takes_longer_than_its_key` and `Caches::begin` served shfmt only and go.
- `src/tools/mirror.rs`: `Probe` served shfmt only and goes. `read` becomes `rasp_write::read_to_string` inside `once_a_file_is_free`.
- `src/tools/mod.rs`: `outcome.add_fixed` from this side, because the count goes into the tally of the run.
- `src/ci/import/mod.rs`, guides for cache, i18n, init and lint, `local-ci.astro`, `performance.astro`: the sentences of docs-match from this side, those about ShellCheck fixes from land-65, and shfmt is no longer a downloaded tool.

### land-70 (land-70 at a85c83a0a)

- `src/tools/shell.rs`: land-70 repairs how rasp calls shfmt. That call is gone here, and with it `format_all`, `run_shfmt`, `shfmt` and the module `end_words`, which works around a fault of shfmt: it writes `<< -EOF` as `<<-EOF`. The port does not have that fault. Both tests of `tests/fmt_here_document.rs` of land-70 were run against this branch and pass, so the file stays as it is. The advice to add a first line for bash is in the built in path.
- `src/tools/rubocop.rs`: both. The script that is written with `keep_script` holds `CORRECTIONS` and `ONLY_ASKED`.
- `src/tools/mod.rs`: `why_no_text` from this side, which gives the reason (a NUL byte or no UTF-8), with the call `skipped::unchecked` of land-70 for that reason.
- `src/pipeline/{mod,cache}.rs`: this side adds the state of `buf breaking` to the key of a lint task, land-70 the config files around the folder of the task. The key holds both.
- `crates/rasp-write/src/workers.rs`: the factor `SHARE_FOR_STACKS` of land-70.
- `src/audit/mod.rs`, `src/env/mod.rs`, `src/migrate/eslint.rs`, `src/deadcode/js/mod.rs`: the checks of both sides follow each other. Neither replaces the other.
- `tests/{audit_fix,few_open_files,ruby_fix_keeps_programs}.rs`, guides, `pipelines.astro`, `DIVERGENCES.md`: the tests, helper modules and rows of both.

### land-71 (land-71 at 4b4961e7f)

- `src/tools/shell.rs`: `keeps_meaning` is the module `fixes` in land-71, which knows more codes. Take it, and keep the condition that the script is in no other language (`other::is_other_language`) and the modules `embedded` and `other`.
- `src/tools/mod.rs`, `src/cli.rs`: land-71 adds `--diff` to `rasp lint`. This side adds the comparison with the last state. Both run. A run with `--diff` writes nothing, so `fix` is `writes_fixes(..) && !diff`.
- `src/fmt/external_cache.rs`: `key.files(rasp_shell::user_file())` from this side. land-71 names the same files of the user by hand for shfmt.
- `src/pipeline/{mod,cache}.rs`: `around::of` from land-71 with the state of `buf breaking` and `why_never` from this side.
- `src/tools/{proto,rust}.rs`, `src/canonical.rs`: the functions of both. `shown_folder` stays visible for `proto_breaking`.
- `crates/rasp-ruby/src/{cop,config/mod,config/tests}.rs`: `loses_code` of land-71 covers `loses_comment` and strings that go on in later lines. The tests of both stay.
- `languages.astro`, `pipelines.astro`, `DIVERGENCES.md`: the plugins that land-71 builds in, and the shell and Terraform sentences of this side.

### land-72 (wip-land-72 at daeb912dd)

It brings the ports of ktlint and google-java-format, and this branch the port of shfmt. After both, only RuboCop is started for formatting.

- `src/fmt/mod.rs`, `src/tools/{mod,shell,shell_scripts,missing,java,proto,php,rubocop}.rs`, `src/watch/depends.rs`: no side may bring back the call of an outside formatter that the other replaced. The list of formatters that work in batches is RuboCop alone. `note_replaced` also names `RASP_GOOGLE_JAVA_FORMAT`, `RASP_GOOGLE_JAVA_FORMAT_JAR` and `RASP_KTLINT`.
- `src/engine.rs`: the reasons for a refused file from this side, the changes of land-72 around them.
- `src/deadcode/{mod,js/mod,js/parse}.rs`: docs-match names settings of knip that rasp does not read (`notes`), land-72 does the same (`unread`). Keep one list. The one of docs-match also stops at a value of a wrong type. `rasp_crash::reading` of land-72 goes around `read_module` with the argument `self.tells` of this side, and the fields `entry`, `role` and `is_outside` all stay.
- `crates/rasp-oxc-formatter-markdown`: the math labels of this side inside `parse_lines` of land-72.
- `crates/rasp-oxc-linter/src/{lib,service/mod}.rs`: the exports of both.
- `Cargo.toml`, `THIRD-PARTY.md`, `_typos.toml`: the union, with the features of both for `nix` and `rustix`.
- `tests/{child_limits,honest_formatters,missing_tools}.rs`, the guides for cache, fmt, lint and mcp and the pages `configuration`, `languages` and `performance`: tests that need an outside formatter use RuboCop, and the pages name neither shfmt nor ktlint nor google-java-format as a tool that is started. More tests use ktlint or google-java-format for that. They merge without a conflict, but fail afterwards: `odd_folders`, `unprepared_system`, `tool_downloads`, `tool_failures`, `shared_format_runs`, `fmt_second_run`, `cache_honest`, `fmt_cache`, `ktlint_internal_error`, `lint_fix_counts`, `infra_lint`.

### land-73 (wip-land-73 at 9fe64f8a9)

- `src/strict.rs`: `LEAVE_OUT` of land-73 and `WAY_OUT` of this side are one sentence in two wordings. Keep one constant. The text of this side is what `tests/kept_files_checked.rs` and `tests/honest_strict.rs` expect.
- `src/tools/mod.rs`: `why_no_text` from this side, as above.
- `src/oxlint.rs`, `crates/rasp-oxc-linter`: both merge by themselves since the newer state.

### land-74 (wip-land-74 at c8667d1fb)

- `src/cli.rs`, `src/strict.rs`: this side ends a check that left files out with one line that names the way out, land-74 names the files that were given by name and left out (`name_left_out`) and passes on whether the run has failed anyway (`conclude_after`). Call `conclude_after`, then `name_left_out`, then `name_the_way_out` under the conditions of this side (`stops`, `has_left`), which `tests/kept_files_checked.rs` and `tests/honest_strict.rs` check.
- `src/deadcode/js/mod.rs`: land-74 runs the loop over the workspaces in parallel, this side adds what is only for development (`dev_only`) in the same loop and asks for it when the files of a project are sorted. Take the parallel loop and put both uses of `dev_only` into it. The lines `deadcode js` and `watch` of `scripts/bench.py count` show whether it stays fast.
- `src/tools/php.rs`: `corrected` takes the folder from land-74 and joins it to the path. The conditions for a PHP version and for comments stay from this side.
- `.github/workflows/twice.yml`: both triggers, `workflow_call` and `pull_request`. `crates/rasp-shell/**` belongs into the paths.
- Guide for init: both.

### The session joined (wip-joined at 5d570967a)

It holds land-65 to land-74 and conflicts in 36 files, which are named above. Merge the stack straight into this branch, or this branch into the stack. Its only finished branch, `stack-68`, is train-68 and is part of this branch.

The branch `wip-land-75` could not be deleted: GitHub refused it with HTTP 403. It is an older state of this branch, holds nothing more and can go.

LAND READY 330b803ef582851a10e077c11048d084a196e448 9266c924ffd92237680db7f01b6e15254e857abf
