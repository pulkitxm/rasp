# Options and settings that rasp ignored or misread (BG2)

Branch `options-honest`, from `true-docs` at 63fe9a57b with `origin/main` at 027838e07 merged.
The numbers are those of DOCS.md on `landnotes-true-docs`.

Unless another file is named, the tests are in `tests/honest_options.rs`.

## The numbers

### 3. Suppression comments

- Before: `rasp-ignore custom/my_rule` silenced every rule on the line, because the id was cut at the underscore and nothing was left. The same happened with any id that starts with a character rasp did not read.
- After: only a comment that names nothing at all means every rule. Whatever rasp cannot read as an id silences nothing. `--` starts a reason, and the end of a comment (`*/`, `-->`, `#}`, `--]]` and others) does not belong to an id.
- Test: `an_ignore_comment_silences_what_it_names_and_nothing_else`: 66 ids, most of them random (underscores, dots, slashes, letters that are not ASCII), in 24 kinds of comment and six forms each.

### 4. `rasp check --rule custom/<id>`

- Before: checked nothing and ended with 0.
- After: `my_rule` and `custom/my_rule` both work, in `--rule`, `[rules]` and `[[overrides]]`. An unknown rule is a usage error with exit code 2. Unknown rules, engines and options of a rule in rasp.toml are refused too.
- Tests: `check_takes_both_spellings_of_a_custom_rule_and_no_unknown_one`, `both_spellings_of_a_custom_rule_set_its_level`.

### 5. `rasp deadcode`

- Before: `--include bogus` found nothing and ended with 0. `-W nope` reported every workspace, and `-W one --fix` also changed other workspaces.
- After: unknown names in `--include`, `--exclude`, `--fix-type` and `-W` are usage errors with exit code 2, as in knip (knip does not refuse a wrong `--fix-type`, rasp does). `--min-confidence` takes 0 to 100. `-W one --fix` changes only that workspace. Unknown types in knip.json get a warning, as in knip.
- Test: `deadcode_refuses_names_it_does_not_know`.

### 6 and 7. Ranges of `rasp fmt`

- Before: `--range-start 9 --range-end 12 a.py` formatted the whole file. `--range 2-2 --check a.js a.py` dropped a.js.
- After: the byte offsets reach ruff's range formatter. A range needs exactly one file or `--stdin-filepath`; anything else ends with exit code 2 and changes nothing.
- Test: `a_byte_range_of_python_changes_only_its_statement`.

### 11. `rasp audit web`

- Before: any name in `[audit.web.static.rules]` was accepted, `EMPTY --static-only` passed on 0 pages, `runs = 0` counted as 1.
- After: all three are refused with exit code 2, and so are negative budgets. Found on the way: `--static-only` ignored `--runs`, `--form-factor`, `--chrome`, `--baseline` and `--update-baseline`, and a `--page` that the folder does not have. They are refused now.
- Test: `the_static_audit_refuses_what_it_cannot_do`.

### 13. `rasp doctor packs show`

- Before: `warn` for a custom rule without a level.
- After: `error`, as the doctor reports it. Found on the way: `[doctor.rules]` accepted any name, and a level for a custom rule of a pack was accepted and had no effect. Unknown names are refused, and the level of a pack's own rule works in both spellings.
- Tests: `a_pack_rule_without_a_level_is_shown_as_the_error_it_is`, `the_doctor_refuses_rules_it_does_not_know`.

### 14. `licences` and `tuple`

- Before: a file named `LICENSE` stayed as it was with `[fix] include = ["licences"]`. `type = "tuple"` was always refused.
- After: `LICENSE`, `COPYING`, `LICENSE-MIT` and the like are read as prose and fixed. Spelling in them is only reported, as in every plain text file (`t.txt`). A tuple works, and an option that a type does not use is refused.
- Tests: `a_category_can_be_fixed_when_the_config_says_so` in `tests/kept_files_sealed.rs`, unit tests in `src/schema/zod.rs`.

### 15. Variables

- Before: `RASP_OFFLINE=0` counted as offline for downloads. Each variable had its own idea of "off".
- After: one reading for all switches (`src/variables.rs`): empty, `0`, `false`, `no` and `off` in any case are off. An empty path or tool variable counts as not set.

| Variable | Before | After |
| --- | --- | --- |
| `RASP_OFFLINE`, `RASP_NO_CACHE`, `RASP_NO_DAEMON`, `RUFF_NO_CACHE`, `CI`, `GITHUB_ACTIONS`, `FORCE_COLOR`, `CLICOLOR_FORCE` | differs by place | one reading |
| `RASP_GO`, `RASP_CARGO`, `RASP_DART`, `RASP_RUBOCOP`, `RASP_JAVA`, `RASP_<TOOL>`, `RASP_AUDIT_CACHE`, `RASP_LIGHTHOUSE`, `JAVA_HOME`, `RUBOCOP_CACHE_ROOT` | empty was a path | empty is not set |
| `CHROME_PATH` that is not a file | ignored, another Chrome was used | error |
| `RASP_JAVA` that does not start | ignored, another Java was used | said once, then another Java |
| `RASP_DAEMON_AFTER_MS`, `RASP_DAEMON_WAIT_MS`, `RASP_DAEMON_IDLE_SECS` that are no number | ignored | error with exit code 2 |
| `RASP_CACHE_MAX_SIZE`, `RASP_LINT_JOBS`, `RASP_TOOLS_DIR`, `RASP_CACHE_DIR`, `RASP_TOOLS_MIRROR`, `RASP_SKIP_HOOKS`, `RASP_STRICT` | right | unchanged |

- Tests: `a_switch_that_says_no_is_off`, `a_variable_that_names_no_program_is_said`, `a_value_that_means_no_is_off` in `src/variables.rs`.

### 16. The installers

- Before: install.ps1 failed for `0.1.6` and ignored `RASP_NO_MODIFY_PATH`. install.sh took only `1` for it.
- After: both take a version with and without the `v`, and both read `RASP_NO_MODIFY_PATH` like every other switch.
- Tests: `tests/install_ps1.rs` (skipped where there is no PowerShell; run here with PowerShell 7.4.10), new checks in `scripts/test-install-sh.sh`.

## What the scripts found

One script gave wrong values to every key of `rasp schema`, the other to every option in every `--help` (769 command lines).

Keys that were accepted and are refused now:

- A list where a table belongs: `files = [["a"]]` was read by position as `exclude = ["a"]`, and an empty list was taken for an empty table in 24 sections, such as `ci`, `limits` and `lint`.
- `root` with a value that is no boolean.
- Empty `files`, and empty globs in them, in `[[overrides]]`, `[[fmt.overrides]]`, `[[custom]]`, `[[schema.mappings]]` and `[[schema.rules]]`; empty globs in `[files] exclude`.
- Empty `pattern` or `message` of a custom rule, empty `schema` of a mapping.
- A broken `[schema]` section, which `rasp schema validate FILE` ignored.
- `[env.vars]`: options that the type does not use, `min` above `max`, names that are no variable. `[env] example` that does not exist. `[env] files` that matches nothing gets a warning, because an ignored `.env` is missing in CI on purpose.
- `[i18n]`: `source` and `locales` that no file has, `paths` that match nothing, an empty `key-separator`, `batch-size = 0`, an agent with an empty `command`.

Options that were accepted and are refused now: `loc --types` with an unknown language, `fmt --ignore-path` with a missing file, `i18n translate --agent`, `--key`, `--apply` and `--batch-size 0`, `i18n extract --function` with no name, `i18n split --depth 0`, and those of `audit web` and `deadcode` above.

The first script is now `tests/config_wrong_values.rs`: every key gets values of every other type, and every table an unknown key, 4,714 configs in all. A new key is covered by itself.
The others are in `values_that_name_nothing_are_refused`, `options_that_name_nothing_are_refused` and `an_env_list_that_matches_no_file_is_said`.

## Left as it is

- Misspelled rules of a known engine in rasp.toml, such as `shellcheck/SC9999`: engines have no list that rasp can check. The page says so.
- `loc --columns` below the smallest width is raised to it, as in tokei, and an existing test asks for that. The page says so.
- A glob that matches no file (`--exclude`, `[files] exclude` and the like) is accepted, as in every such tool.
- `rasp files` and `rasp grep` keep the behaviour of fd and ripgrep.
- For BG1 (`src/pipeline`): `--affected zz-bogus` runs everything instead of naming the unknown revision, `--parallel 0` counts as 1, and an empty name in `env` of a task is accepted.
- Custom ids with a blank or a comma stay valid. They cannot be named in a comment, and the page says so.

- `min` above `max` in `[[schema.rules]]` is accepted; no value can satisfy it, so every file is reported.
- `[doctor.rules]` takes any `swiftlint/<name>`, because rasp has no list of them.

## Checks

All on the pushed commit, on Linux, with the versions of the other tools that CI installs (clang-tidy, ktlint, Swift and some others only as far as rasp installs them itself).

- `cargo test --workspace --no-fail-fast`: 721 test programs, 8909 passed, 1 failed, 13 ignored. The one that failed, `every_powershell_step_runs_on_its_own`, failed because of the makeshift `pwsh` that was installed here to test install.ps1. It passes without it.
- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and the clippy line of CI for the workspace: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: passes, with a stand-in for the C compiler. Nothing was run on Windows or macOS.
- As a user that is not root: `tests/honest_files.rs` and 27 more test programs, all that take a permission away and the new ones, pass. Two tests of `tests/watch` failed once while four programs ran side by side, and passed in four runs after that.
- All 13 tests of `tests/honest_options.rs` fail with rasp built from 63fe9a57b, each because of its fault.
- `scripts/bench.py count` against 63fe9a57b, built as in CI: no command needs more than 1.3% more instructions (`lint warm`; all others at most 0.1%).
- `scripts/test-install-sh.sh sh bash`: 46 passed. zsh and fish were not there.
- The site builds, and `rasp schema` equals `schema/rasp.schema.json`.

FIX READY 42133f7d898e3109163dabf621a8d31db6c1c1a3
