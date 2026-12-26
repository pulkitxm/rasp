# land-62: train-ci-parts, agents-truthful and options-honest

## What the branch holds

| Commit | Content |
| --- | --- |
| c4d3024e8 | Merge of agents-truthful (773a93ce3) into c1f7ce467 |
| 8dd5b0ceb | Merge of options-honest (42133f7d8) |
| 16ba1f1ac to 766594ab8 | Repairs of this review, each with its test |
| 2e3377251, 6cad2e721, 29fda094f | Merges of train-ci-parts, the last one at 4773365a8 |
| 248aa1b83 | Repair of the build without default features |
| eab5a8374 | Merge of land-61 (fff2d5a06): agents-truthful, rustfmt-same and the fixes of that session |
| last commit | Merge of main (2a970346e, #982). No file changes by it |

So the branch is land-61 plus options-honest, on the newest train-ci-parts.

## Conflicts

The train holds true-docs (63fe9a57b) as one squashed commit, so git does not know the common base and shows five conflicts, three of them false. Both merges were made with 63fe9a57b as the base. Then exactly the conflicts of the brief are left:

- `tests/watch/unix.rs` (both merges): the form of the base is kept. Apart from that the change set of the first merge equals that of agents-truthful line for line.
- `src/cli.rs`, `lint_format`: the names of agents-truthful (`lint_formats::as_rasp`) and the switch of options-honest (`GITHUB_ACTIONS=0` is off) are both in the function.
- `site/src/data/guides/mcp.ts`: git merged it, and both texts are there.

- `tests/watch/main.rs` (last merge of train-ci-parts): both sides had repaired the same three tests. The stricter form of this branch is kept; see the section about tests/watch.
- land-61: none. agents-truthful was in both branches by the same commit.
- main (2a970346e): git shows conflicts in `src/python.rs` and `tests/watch/main.rs` that are not real, because it does not know that #982 is train-ci-parts. The files of main are equal to those of 4773365a8 (same git tree), which was merged before. So the merge keeps every file of the branch as it was tested.

## Is anything refused that is right?

Yes, in ten places. All are repaired, and each has a test in `tests/honest_options.rs` that fails without the repair.

| Refused although right | Now | Official tool |
| --- | --- | --- |
| `[i18n] paths` in a project without a locale file | a warning; an error only when locale files are found elsewhere, and the message names them | |
| `[env] example = ".env.example"` before the file exists | a warning for names that end in `.example`, `.sample`, `.template`, `.schema`, `.dist` or `.defaults` | |
| `rasp fmt --ignore-path .my` in a subfolder with its own `.my` | read from the current folder, then from the root. Before options-honest the file had no effect at all | oxfmt 0.84.0 reads it from the current folder |
| `rasp loc --types NotALanguage` | a warning, and the count of tokei. `filters_match_tokei` in `tests/loc_parity.rs` failed: it runs only when `tokei` is installed | tokei ignores the name |
| `rasp loc --types "Python,"` | accepted | tokei accepts it |
| `rasp i18n extract --function i18n.t`, `this.$t` | accepted | |
| `rasp i18n translate --agent codex` without codex, when nothing has to be asked (`--apply`, nothing to translate, `--print-prompt`) | accepted for agents that rasp knows | |
| `rasp deadcode -W packages/a/`, `./packages/a/`, `./` | accepted | knip refuses the slash at the end |
| `rasp deadcode -W ./web` in a repository without a `package.json` in its root | accepted | |
| `@type=string()` and `string(min=1,)` in an env schema | accepted | |

One test on `options-honest`, `options_that_name_nothing_are_refused`, asked for the refusal of `loc --types Rust,zz`. It contradicts `filters_match_tokei`, which is older and follows the official tool. That one line became `an_unknown_language_is_named_and_left_out_as_in_tokei`, which checks the count, the warning and the exit code.

## Other faults found and repaired

- `rasp fmt --ignore-path MISSING` formatted the Python files first and refused then. It writes nothing now (`a_refused_format_run_writes_nothing`).
- `GITHUB_ACTIONS=0` was still on in two places of `rasp run`. They read it like every other switch now (`a_switch_that_says_no_is_off`).
- `tests/daemon.rs` used `max-file-size = { max = 60 }`. Since options-honest that is an error, so one of its random configs only tested a refusal. It is `max_bytes` now.
- `--no-default-features` did not compile: options-honest calls `python::byte_range`, and `src/python_lean.rs` did not have it. The job of CI that builds without default features is the test for it.
- clippy refused a slice that may panic in the message about an unknown workspace. It was in a repair of this review.
- Messages that did not say where or what is allowed: empty globs and texts, `expected a nonzero usize`, `--function`, `--agent`, an empty agent command, an empty `key-separator`, names of variables, `@type` options, options of a `[[schema.rules]]` type, unknown workspaces (`a_refused_value_is_named_with_its_key_and_what_is_allowed` and the tests above).

## Left refused on purpose

- `[i18n] locales` that names a language without a file while other languages have one. Existing tests ask for it. The examples of the i18n pages name `fr` and `ja`, which is right for a project that has them.
- `rasp fmt --range` with a folder that holds one Python file. ruff accepts it. The page and the message say one file.
- `rasp deadcode -W 'packages/*'`. knip accepts the glob, rasp never applied it: before, it reported every workspace.
- `rasp fmt --ignore-path MISSING`: oxfmt refuses it too, prettier does not.

## The two tests of tests/watch

The notes of options-honest do not name them, and that branch changes nothing in `src/watch`. Its `tests/watch` ran here eight times, four side by side, next to a build. Four tests failed at least once:

| Test | Failed on options-honest | Reason |
| --- | --- | --- |
| `fixes_and_formatting_do_not_start_another_run` | 4 of 8, later 12 of 12 | After the save it waited for two seconds of silence. On busy cores the first run needs longer, so the test read a file that nobody had fixed yet |
| `files_that_a_config_above_excludes_are_not_rewritten` | 4 of 8, later 12 of 12 | the same |
| `a_file_that_a_fix_must_leave_alone_is_not_rewritten` | 4 of 8, later 12 of 12 | the same |
| `unix::a_cancelled_go_tool_leaves_nothing_in_the_temp_folder` | 1 of 8 | The stand-in for go wrote its mark with `echo ... > mark`. The shell creates the file first and writes then. When rasp was stopped in between, the mark was empty |

The two of that report are most likely among them; which two cannot be known from its text. rasp itself did nothing wrong in any of the four.

- `wip-watch-late-events` does not change these tests.
- `wip-watch-wake-ups` (f1345fb52) changes the first three. With its form of the tests and the same load, 5 of 36 runs still failed: the file was fixed in time, but the summary came more than two seconds later. It does not change the fourth.
- The newest train-ci-parts (4773365a8) repairs the first three in its own way: it waits for the first summary and then for two seconds of silence. Measured beside the form of this branch under equal load: both pass 24 of 24 with 16 processes at once. With 40 processes at once the train's form of `fixes_and_formatting_do_not_start_another_run` fails 4 of 40, this branch passes 40 of 40.
- So all four are repaired here. The first three wait until the files read as they must, then for the first summary (with `next_and_quiet` of the train), and then for four seconds of silence instead of two. The fourth moves the finished mark into place. No check was dropped, and the extra check of the train is kept.
- Runs of the repaired forms on 4 cores, all passed: the first three 30 with 10 processes at once, 56 with 16 and 40 with 40; the fourth 30 with 10. The old form of the first three failed 4 of 4 next to them.
- When `wip-watch-wake-ups` lands later, it conflicts in these three tests. Keep the form of this branch there.

## What users have to change (for the release notes)

Configuration

- `rasp.toml`: `root` takes only `true` or `false`.
- `rasp.toml`: a section is a table. `files = [["a"]]`, `lint = []` and the like were read by position or as empty; write `[files]` with its keys.
- `rasp.toml`: a rule in `[rules]`, `[[overrides]]` or `[doctor.rules]` has to exist (`rasp rules` lists them, `rasp doctor packs show <PACK>` those of a pack). Remove or correct a misspelled one. Rules of an engine such as `shellcheck/SC9999` are not checked.
- `rasp.toml`: an option of a rule has to be one that the rule takes, in the right type. `max-file-size = { max = 60 }` did nothing; write `max_bytes = 60`.
- `rasp.toml`: a rule of another tool or section moves out of `[rules]`: one of oxlint to `.oxlintrc.json`, one of `rasp i18n check` to `[i18n.rules]`.
- `rasp.toml`: a custom rule may be written as `my_rule` or `custom/my_rule`, but not as both in one table.
- `[[overrides]]`, `[[fmt.overrides]]`, `[[custom]]`, `[[schema.mappings]]` and `[[schema.rules]]`: no empty `files` list and no empty glob. For a custom rule about every file leave `files` out.
- `[files] exclude`: remove empty globs.
- `[[custom]]`: `id`, `pattern` and `message` may not be empty.
- `[[schema.mappings]]`: `schema` may not be empty.
- `[[schema.rules]]`: a type takes only its own options (a `string` has no `gt`, an `enum` has only `values`); the message lists them. `type = "tuple"` works now and needs `of`.
- `[schema]`: a broken section also stops `rasp schema validate FILE`.
- `[env.vars]`: a name has to be the name of a variable, `values` needs `type = "enum"`, `pattern` needs `type = "regex"`, `min` and `max` need a string or a number, and `min` may not be above `max`.
- Env schema files: remove unknown options from `@type=...(...)`.
- `[env] example`: a file that does not exist is an error, unless its name ends in `.example`, `.sample`, `.template`, `.schema`, `.dist` or `.defaults`; then it is a warning until the file is there.
- `[i18n]`: `source` and every entry of `locales` need a locale file as soon as the project has any. Add the file of a new language first, or list the language later.
- `[i18n] paths`: a pattern that matches nothing is an error when rasp finds locale files elsewhere in the project, and a warning when there are none yet.
- `[i18n]`: `key-separator` may not be empty, `batch-size` is at least 1, and the `command` of an agent may not be empty.
- `[audit.web]`: `runs` is at least 1, budgets are not negative, `mobile` and `desktop` hold no `mobile` or `desktop` of their own, and `[audit.web.static.rules]` takes only the rules of the static audit.
- `knip.json`: a `rules` level that is not `error`, `warn` or `off`, or a key of the wrong type, is an error as in knip. Unknown issue types and keys that rasp does not apply get a warning.
- Suppression comments: `rasp-ignore custom/my_rule` silences only that rule now. A comment that relied on silencing the whole line has to name the other rules too, or no rule at all.

Commands

- `rasp check --rule X`: X has to be a rule that `rasp check` runs, otherwise exit code 2.
- `rasp deadcode`: `--include`, `--exclude`, `--fix-type` and `-W` take only known names, and `--min-confidence` 0 to 100. `-W one --fix` changes only that workspace.
- `rasp fmt --range`, `--range-start`, `--range-end`: exactly one file or `--stdin-filepath`; name the file where you named its folder.
- `rasp fmt --ignore-path F`: F has to exist. It is looked up from the current folder first, then from the project root. Before, a file in a subfolder was ignored without a word.
- `rasp loc --types`: an unknown language still counts nothing, and gets a warning on stderr.
- `rasp audit web --static-only`: drop `--runs`, `--form-factor`, `--chrome`, `--baseline` and `--update-baseline`, which only Lighthouse uses. A folder without a page, and a `--page` that is not there, end with exit code 2.
- `rasp i18n translate`: an unknown `--agent`, a `--key` that matches nothing, an `--apply` file that does not exist and `--batch-size 0` end with exit code 2.
- `rasp i18n extract --function`: the name of a function, such as `t`, `$t` or `i18n.t`. `rasp i18n split --depth` is at least 1.
- `rasp hooks run X`: X has to be a hook that git knows.
- `rasp run`, `rasp ci`, `rasp plan` with `--affected=REF`: an unknown REF ends with exit code 2, also when every task is cached. Fetch the branch first in a shallow clone.
- `rasp lint --format X`: an unknown X ends with exit code 2.
- `rasp lint --format json-lines`: one finding on each line in every project. A script that read one JSON document reads `--format json` instead.
- `rasp lint --format json` and MCP: `fixesApplied` and `fixed` hold the real number of problems solved, where they were always 0.
- MCP: every tool and prompt refuses an argument that it does not know. Remove such arguments from scripts.

Variables

- Every switch (`CI`, `GITHUB_ACTIONS`, `RASP_OFFLINE`, `RASP_NO_CACHE`, `RASP_NO_DAEMON`, `RUFF_NO_CACHE`, `FORCE_COLOR`, `CLICOLOR_FORCE`, `RASP_NO_MODIFY_PATH`): empty, `0`, `false`, `no` and `off` mean off. Where `RASP_OFFLINE=0` was set to be offline, write `RASP_OFFLINE=1`.
- `CHROME_PATH` has to be a file. Unset it to let rasp look for Chrome.
- `RASP_DAEMON_AFTER_MS`, `RASP_DAEMON_WAIT_MS` and `RASP_DAEMON_IDLE_SECS` have to be whole numbers.
- `RASP_JAVA` that does not start is said once, and another Java is used.
- A tool variable or `JAVA_HOME` that is empty counts as not set.
- `rasp fmt` of Rust (from rustfmt-same in land-61): comments, imports and macro calls are formatted as rustfmt does. Run `rasp fmt` once after the update, or `rasp fmt --check` may fail in CI.

## What was tested

On Linux, 4 cores. The last runs were made on eab5a8374, which holds land-61. The last commit of the branch only merges main and has the same files (same git tree). The whole suite had passed once before on 29fda094f, without land-61: 8975 passed, 0 failed, 13 ignored.

| Check | Result |
| --- | --- |
| `cargo test --workspace --locked --no-fail-fast` | 8996 passed, 0 failed, 13 ignored |
| `cargo nextest run --locked --no-default-features --bin rasp` | 1102 passed |
| `cargo fmt --all --check` | clean |
| clippy with `-D warnings`: `--all-targets`, and both lines of CI with `--workspace` | clean |
| `cargo check --all-targets --target x86_64-pc-windows-msvc` | clean, with the stand-ins for the C tools from `scripts/clippy-elsewhere.py` |
| `scripts/clippy-elsewhere.py` | clean |
| `scripts/bench.py count --limit 3`, built as in CI, train f0d11bc57 against eab5a8374 | every command within 0.2%, `fmt rust` 0.8% fewer |
| `rasp schema` against `schema/rasp.schema.json` | equal |
| Site: `npm ci`, `npm run build` with this binary | builds |
| Site: `bun test ./tooling ./integrations` | 185 of 186; the last one needs WebKit, which is not installed here |
| Names of the tests | none of options-honest (42133f7d8), agents-truthful (773a93ce3), land-61 (fff2d5a06) or train-ci-parts (4773365a8) is missing, and there are as many `#[ignore]` as before (30) |

Every new or changed test ran 30 times with 10 processes at once on 4 cores, next to release builds (load about 40): 63 tests, all 30 of 30, on 766594ab8. That is every new or changed test of both branches and of this review; the watch tests have their own section. The tests of `tests/install_ps1.rs` return early without PowerShell, so they ran 30 times with PowerShell 7.6.0. `windows_has_powershell` exists only on Windows.

As a user that is not root: `honest_files` (26), `hard_links`, `honest_owner`, `unsaved_fixes`, `scoped_files`, `audit_fix`, `ci`, `ci_import`, `ci_linters`, `clang_tidy_sources`, `fmt_unchecked`, `hooks_migrate_pre_commit`, `hostile_trees`, `java_closed_files`, `ruby_built_in`, `rust_parity`, `sql_dialects`, `sql_safety`, `dart_projects`, `dart_parity`, `docker_parity`, `daemon`, `watch`, `honest_options`, `buf_folders`, the tests of rasp-write and the unit tests of the cache, the daemon and the installer. All pass. The parity tests among them ran there without most official tools; the whole suite ran them with the tools, as root.

Base and branch side by side, the only differences are the ones intended:

- 675 configurations from the pages, the tests and the examples of the schema, 4020 more made from the schema (every key with several right values, at the root and in a workspace) and 300 of tasks, pipelines, hooks and overrides. The keys of `[audit]` were sampled.
- 521 command lines of the pages and of `--help`; 363 could run here.
- `rasp init` and `rasp config migrate` in 27 public repositories: their output is accepted.
- 53 public repositories: `deadcode` on the full clones is the same in 50. The other three only get warnings, and they are right: astro (`tags`), langfuse (`ignoreFiles`, `tags`), mermaid (`classMembers` in `rules`). `fmt --check`, `lint`, `check`, `spell` and `schema validate` on reduced copies: 265 of 265 the same. No new error in any of them.
- Every switch and tool variable with each documented value, with `CI` set and not set: no right value is refused.

## Every test that failed, and why

| Test | Reason |
| --- | --- |
| `filters_match_tokei` in `tests/loc_parity.rs` | fault of options-honest, repaired (see above) |
| the four tests of `tests/watch` | see their section, repaired |
| the build without default features | fault of options-honest, repaired |
| `docker::rules::options::tests::the_installed_programs_name_the_same_options` in rasp-ci | this machine: `dnf` needs Python 3.12 and `python3` is 3.11. It passes when `dnf` runs with 3.12 |
| `schema::zod` unit test, and my own test about ignore files | the first compared the old text of a message, the second made its folder a project root by mistake. Both corrected in the commits that changed them |
| 5 tests of `hard_links` and all of `daemon` as another user | my setup: no certificates for the download of shfmt and lychee, and a folder of the build that this user could not write to. They pass since both are there |
| 3 tests of `install_ps1` | my setup: PowerShell in a mode without cultures cannot load its archive module. They pass without it |
| `every_command_survives_every_hostile_tree`, 3 tests of `kotlin_parity` | stopped, not failed: an earlier run of the whole suite reached its time limit. The first one spends minutes on deleting many files on the disk of this machine. All pass in the last run |

## What could not be tested

- macOS and Windows: only compiled and linted. The changed tests use nothing special of Linux; the four tests of `tests/watch` wait for a state of the files and not for a time, so late events only make them slower.
- 158 of the 521 command lines were not run side by side: they start a server or a watch (`mcp`, `lsp`, `watch`, `daemon`), or another program than rasp.
- One test of the site needs WebKit.
- Official tools that do not run here, such as swift-format: their parity tests return without a comparison.
- No CI run was started, as ordered.

## Left to others

- `land-61` came to origin while the last tests ran. It was merged and the tests were repeated. Its own report is on `landnotes-61`.
- The faults that land-61 names as left are left here too.
- No fault of agents-truthful was found beyond those that land-61 repaired. rustfmt-same was not reviewed here, only tested.

LAND READY fb7d38d18bb6257e4125b71fcbb7fe2366b63a0c 2a970346e2207cea1112744347c053665a23eb13
