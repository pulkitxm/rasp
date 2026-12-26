# UPG: from rasp 0.1.6 to the next release

## How the finish line was reached

- Old side: the 0.1.6 binary of the GitHub release (x86_64 musl). New side: a build of this branch on `origin/main` at `ca7944c5`. The version was set to 0.1.7 for the tests only, because the caches are keyed by the version.
- 69 public projects of `eval/repos.toml` in all languages, each with `check`, `lint`, `fmt --check`, `spell`, `deadcode`, `doctor`, `workspaces` and `tasks`, first with 0.1.6 and then with the new build in the same folder and with the same home folder. After that 0.1.6 again.
- 68 of them formatted with 0.1.6 until `fmt --check` passed, then checked with the new build.
- 48 small projects for the points of the task, 97 samples of `rasp.toml`, the output of `rasp init` and `rasp config migrate` of 0.1.6 on 8 projects.
- `origin/train-67` does not exist any more. `origin/train-67-2` at `0b970b23`, which replaced it, and later `origin/train-69` at `ed69aeb0`, which holds the newer `train-67-2` as well, were each merged with this branch in a separate folder. See "The next train".

## Everything that behaves differently

"Same" means the same text and exit code. `->` is from 0.1.6 to the new version.

### Exit codes and results

| # | Command and project | 0.1.6 | New | Verdict and sentence for the release notes |
| --- | --- | --- | --- | --- |
| 1 | `rasp fmt --check` with a file that is not UTF-8 | exit 0, `warning: a.js could not be read as UTF-8 text, so it was left unformatted` | exit 2, `rasp: 1 file was not checked: 1 could not be read as UTF-8 text`, then the way to leave it out | Wanted, the message was a fault (repaired, fix 4). "`rasp fmt --check` ends with exit code 2 when it could not check a file. Add files that you leave out on purpose to `exclude` under `[files]`." |
| 2 | `rasp fmt --check` in express and gaia: HTML with template code | exit 1 for other files, a warning for these | exit 2, `2 files were not checked: 2 holds template code that a new layout could break` | Wanted, same sentence as 1. |
| 3 | `rasp fmt --check` in leveldb and btop: C and C++ with `__LINE__` | `would reformat db/c_test.c` | exit 2, `failed db/c_test.c  formatting would change the code, the file is left as it is: __LINE__ in line 63 became 58` | Wanted. "rasp does not format a C or C++ file when that would change what the code does, and says so." |
| 4 | `rasp lint` with a file that is not UTF-8 | exit 1 | exit 2, `cannot check a.js: invalid utf-8 sequence` | Wanted. "`rasp lint` ends with exit code 2 when it could not read a file." |
| 5 | `rasp check`, `spell`, `fmt --check`, `doctor`, `run` with a broken `rasp.toml` in a subfolder, such as a fixture | exit 0, the file was not read | exit 2, `cannot check fixtures/bad; to leave the folder out, add ...: invalid config` | Wanted, the message was a fault (repaired, fix 3). "A `rasp.toml` in a subfolder now applies to the files below it, also when rasp starts above it. One that cannot be read is an error." |
| 6 | `rasp check` with `pkg/rasp.toml` that turns a rule off | exit 1, the rule of the root was used | exit 0, the rule is off in `pkg` | Wanted, same sentence as 5. |
| 7 | `rasp check`, `fmt`, `spell` with `exclude = ["legacy"]` | the folder was checked, only a file of that name was left out | the folder is left out | Wanted. "A folder name in `exclude` now leaves out everything below it." |
| 8 | `rasp check gen/a.js` when `gen` is excluded | `✓ no problems`, `Checked 0 files` | `⊘ no file was checked`, `1 left out by files.exclude`, exit 0 as before | Wanted. "rasp says when it checked nothing." |
| 9 | `rasp check`, `spell`, `lint` with no file to check | `✓ no problems` | `! no file was checked`, exit 0 as before | Wanted, same sentence as 8. |
| 10 | `rasp fmt` on a database migration | exit 0, `formatted migrations/001_init.sql` | exit 1, `not changed, because they are database migrations, which are compared by checksum` | Wanted, the way out was missing (repaired, fix 4). "`rasp fmt` no longer rewrites database migrations." |
| 11 | `rasp lint` with SQL and no dialect (pgtap, pgmq, dbt-utils) | exit 1, the files were read as ansi, 2,742 of the 3,287 findings in pgtap are gone now | exit 2 where a file cannot be read, `rasp chose postgres for 38 files (pgtap.control)` | Wanted, the way out was missing (repaired, fix 5). "rasp finds the SQL dialect by itself. A file that it cannot read ends `rasp lint` with exit code 2; list it in `.sqlfluffignore` to leave it out." |
| 12 | `rasp fmt --check` with SQL and no dialect | `a.sql` passes, it was not read | exit 1 or 2 | Wanted. "SQL that 0.1.6 skipped without a word is formatted now. Set `dialect` under `[sql]` to choose one." |
| 13 | `rasp lint` with Dart and no Dart SDK (dio, fish-redux) | exit 0 or 1, `warning: the Dart SDK is not installed` | exit 2, runs the rules that need no types, names `RASP_DART` and `dart = "off"` | Wanted. "Without the Dart SDK `rasp lint` runs the rules that need no types and ends with exit code 2. Install the SDK or set `dart = "off"` under `[rules]`." |
| 14 | `rasp lint` and `fmt --check` with Ruby and no RuboCop | exit 0, `RuboCop is not installed, so Ruby files were not linted` | the built-in cops run | Wanted. "Ruby is linted and formatted without an installed RuboCop." |
| 15 | The same with a locked RuboCop or a plugin that rasp has not built in (kamal) | exit 0 for Ruby | exit 2, names the gem, `gem install` and `allow_unfollowed_settings = true` | Wanted. "When rasp cannot follow a RuboCop setup it says what is missing, and ends with exit code 2 until you install RuboCop or accept the gap." |
| 16 | `rasp fmt --check` with Swift, Dart and MDX (SnapKit, dio, fish-redux, usehooks) | exit 0, the files were not looked at | exit 1, `would reformat` | Wanted. "Swift, Dart, Ruby and MDX are formatted now. Run `rasp fmt` once after the update." |
| 17 | `rasp deadcode` with Python that does not parse (black) | exit 0 for such a file, a warning | exit 2, `cannot check ...; to leave it out, add it to exclude under [tool.vulture]` | Wanted, the way out was missing (repaired, fix 6). "`rasp deadcode` ends with exit code 2 when it cannot read a Python file." |
| 18 | `rasp deadcode` in airbnb/javascript | exit 1 | exit 0 | Wanted: false findings are gone. |
| 19 | `rasp check` and `fmt --check` in hono, iview-weapp, dayjs: a `build/` folder that git tracks | left out | checked | Wanted. "A folder such as `build` is checked when git tracks its files." |
| 20 | `rasp lint` in Win11Debloat, papercss, CMAK | exit 1 | exit 0 | Wanted: false reports of `json-syntax` (UTF-16) and `links/broken` (links from the root of a website) are gone. |
| 21 | `rasp lint` in leveldb, jq, the_silver_searcher, rules_foreign_cc | `clang-diagnostic-error` in headers | gone | Wanted. "Headers are no longer read alone or as the wrong language." |
| 22 | `rasp check` in kamal, hono | 5 `secrets` findings | gone | Wanted: they were not secrets. |
| 23 | `rasp fmt --check` in projects that 0.1.6 had formatted (astrofy, CleanArchitecture, whoops, Mongoku, mall-admin-web, zustand, usehooks, svelte-sonner) | exit 0 | exit 1 | Wanted, see "Formatting" below. "The formatter follows Prettier 3.10 in more places. Run `rasp fmt` once after the update and commit the result." |
| 24 | `rasp lint` on 200,000 lines with the same declaration | no answer in 100 s | answers | Wanted. |
| 25 | `rasp check --fix` with blanks behind `rasp-ignore trailing-whitespace` | removes them | keeps them | Wanted: the comment is followed. |
| 26 | `rasp doctor` | score | the same exit code; the score moves by a few points, mostly up. Extremes: kamal 40 -> 59, cobra 63 -> 72, HandsOnLLM 40 -> 33 | Wanted. "Scores of `rasp doctor` can move by some points. Check the limit of your pipeline after the update." |
| 27 | `rasp ci`, `rasp watch`, `rasp daemon`, `rasp lsp`, `rasp licenses` in a project with a folder of that name | `rasp ci` checked the folder `ci` | the new command runs | Wanted. "`ci`, `watch`, `daemon`, `lsp` and `licenses` are commands now. To check a folder of that name write `rasp check ci`." |
| 28 | Any command, second run | no process stays | a daemon can stay in the background and ends by itself | Wanted. "`rasp daemon status` shows it, `rasp daemon stop` ends it, `RASP_NO_DAEMON=1` turns it off." |

### Output that scripts read

| # | Command | 0.1.6 | New | Verdict and sentence for the release notes |
| --- | --- | --- | --- | --- |
| 29 | `rasp fmt --check --output-format json` | `[ {...} ]` | `{"diagnostics": [ {...} ], "skipped": [...]}` | Wanted, **breaking**. "The JSON of `rasp fmt --check` is an object. Read `.diagnostics[]` in place of `.[]`." |
| 30 | The same with `sarif`, `github`, `gitlab` | one document per formatter, rule `unformatted` | one valid document for all files, rule `fmt/unformatted`, new GitLab fingerprints | Wanted, **breaking** for a filter on the rule name. "The rule id is `fmt/unformatted`. GitLab shows the findings as new once." |
| 31 | `rasp check --format json`, `rasp lint --output-format json` | `summary`, `failed`, `diagnostics` | also `summary.filesFixed`, `skipped`, `leftOut`; no field is gone | Wanted. "`filesChecked` no longer counts files that were skipped, such as binary files. They are in `skipped`." |
| 32 | `rasp lint --fix --output-format json` | `fixesApplied` is a number | can be `null` when a linter does not say how many | Wanted, **breaking** for a script that needs a number. "`fixesApplied` is `null` when the number is not known. `filesFixed` is always a number." |
| 33 | `--format sarif` | `"uri": "a b.js"` | `"uri": "a%20b.js"`, a note for each skipped file | Wanted: a URI may hold no blank. |
| 34 | `--format github` | one line per finding | the same lines, one more when a file could not be read | Wanted. |
| 35 | `--format junit`, `compact`, `gitlab` of `check` and `lint` | | the same fields; junit counts skipped files, compact ends with their number | Wanted. |
| 36 | Rule names and levels in 69 projects | | no rule has another level. One name is gone: `clang-tidy/clang-diagnostic-visibility`, a warning of a missing include | Wanted. |
| 37 | Private key finding, terminal | the line `-----BEGIN ... KEY-----` was masked | the line is shown, never a line of the key | Wanted: the line holds no secret. |
| 38 | `rasp mcp` | | new tools `ci` and `audit_fix`, new fields; none is gone | Wanted. |

### Settings and variables

| # | What | 0.1.6 | New | Verdict and sentence for the release notes |
| --- | --- | --- | --- | --- |
| 39 | `rasp.toml`: the schema of both versions compared, 97 samples | | no key is refused that was taken, new keys only | Same. |
| 40 | `rasp init` and `rasp config migrate` output of 0.1.6 | | read without a message | Same. |
| 41 | `RASP_CLANG_FORMAT`, `RASP_RUSTFMT`, `RASP_SWIFT_FORMAT`, `RASP_SWIFTLINT` | the named program ran | ignored without a word | Fault, repaired (fix 1): `warning: RASP_RUSTFMT has no effect: rasp formats Rust files itself`. "These variables have no effect, the formatters are built in." |
| 42 | `RASP_HADOLINT`, `RASP_ACTIONLINT`, `RASP_TERRAFORM`, `RASP_TFLINT`, `RASP_BUF` | the named program ran | ignored with a warning | Wanted, same sentence as 41. |
| 43 | `action.yml` | | sets `RASP_STRICT=true` unless told otherwise | Wanted. A workflow of 0.1.6 pins `@v0.1.6`, so this comes only with a new tag. "The action fails when a file could not be checked. Set `strict: false` for the old way." |

| 44 | Config files of 13 tools with less common settings: `.clang-format`, `rustfmt.toml`, `.hadolint.yaml`, `actionlint.yaml`, `.swiftlint.yml`, `.swift-format`, `.tflint.hcl`, `buf.yaml`, `.clang-tidy`, `.editorconfig` for ktlint, `mago.toml`, `_typos.toml`, `.rubocop.yml` | | no setting is refused that was taken. ruff, typos and sqruff have the same version in both | Same, but for the next rows. |
| 45 | `rasp lint` with a plugin in `.tflint.hcl`, such as `aws`, and no tflint | 0.1.6 fetched tflint itself | exit 2, `the rules of its plugins aws did not run ... Install tflint or set RASP_TFLINT, or accept this with skip_plugins = true` | Wanted, **breaking**. "rasp has the rules of tflint and buf built in and does not download these tools any more. If you use a plugin, install the tool, or set `skip_plugins = true`." |
| 46 | `rasp lint` with `custom_rules` in `.swiftlint.yml` | not reported in the sample | reported as `swiftlint/no_x` | Wanted: the project asks for the rule. |
| 47 | `rasp fmt` with an unknown key in `rustfmt.toml` | nothing said | `warning: unknown configuration option`, same exit code | Wanted. |
| 48 | `rasp lint` on a Dockerfile | the texts of hadolint | the same rules, levels and lines, shorter texts | Wanted. "Texts of findings can differ. Compare findings by rule and place." |
| 49 | `rasp spell --fix` | fixes `recieve` in a text that may not be English | names it, `not fixed: it may not be English`, same exit code | Wanted. |

### What 0.1.6 leaves behind

| # | What | With the new version | Verdict |
| --- | --- | --- | --- |
| 50 | Result caches, ruff cache, `.rasp/cache` | not used: the version is a part of every key. The new build gives the same result with the home folder of 0.1.6 and with an empty one (see "Numbers") | Same |
| 51 | Downloaded tools | used when the version is the same, else a new one is fetched next to it | Same |
| 52 | Hooks of `rasp hooks install` | run and stop a commit; `hooks install` writes the same file; `hooks uninstall` works | Same |
| 53 | Agent files of `rasp init --agents all` | the 5 files `rasp/SKILL.md` stayed at the text of 0.1.6 without a word and `--undo` left them | Fault, repaired (fix 2): `.claude/skills/rasp/SKILL.md: updated`. "Run `rasp init --agents` again after the update." |
| 54 | The same command | adds a section about `rasp ci` to the agent files | Wanted |
| 55 | A `rasp mcp` of 0.1.6 that still runs | goes on with the old version until the editor starts it again | Wanted. "Start your editor or agent again after the update." |
| 56 | A daemon, `rasp watch`, `rasp ci`, a language server | 0.1.6 had none of them, so none can be left | Nothing to do |

### The way back and the update

| # | What | Result |
| --- | --- | --- |
| 57 | 0.1.6 on folders and a home folder that the new version used, 69 projects, 6 commands | the same output as before the update |
| 58 | 0.1.6 with the hooks, agent files, caches and `.rasp/doctor.lock` of the new version | works |
| 59 | `install.sh`, 0.1.6 -> new -> 0.1.6, with a running `rasp mcp` and a running daemon | works; the old daemon ends, the next result is right |
| 60 | npm, 0.1.6 from the registry -> local packages of the new version | works |
| 61 | pip, 0.1.6 -> a wheel of the new version -> 0.1.6 | works |
| 62 | `cargo install --path . --locked`, 0.1.6 -> new, with a running daemon | works; the running daemon ends, the next check sees a file that was changed just before it. The same with 0.1.6 put back |
| 63 | `rasp upgrade` | neither version has it |

## Green with 0.1.6, red with the new version

Each cause is a row above. The new version is right in each of them, and each message now names what to do. In the 69 projects as they are, nobody who had exit code 0 gets another one from `check`, `lint`, `fmt --check`, `spell`, `deadcode` or `doctor`. 16 results go from 1 to 2 and 5 from 1 to 0.

### Formatting

68 projects were formatted with 0.1.6 first. 44 or more do not change. Of the files that change, 48 were compared with Prettier 3.10.3 and its Astro and Svelte plugins: 33 are now equal to Prettier. The other 15 are Astro files. They are equal or closer to the plugin when its option `astroCompressHTML` fits the Astro version of the project, which `DIVERGENCES.md` describes.

## Faults and fixes

| Fix | Fault | Test |
| --- | --- | --- |
| 1. Say that a formatter variable of an older release has no effect | four variables from the documentation of 0.1.6 were ignored without a word | `infra_lint::a_variable_for_a_formatter_that_is_built_in_is_named` |
| 2. Bring the agent skill of an older release up to date | the skill of 0.1.6 stayed old, and `--undo` left it | `agents::the_skill_of_an_older_release_is_brought_up_to_date_and_can_be_undone` |
| 3. Name the way to leave a folder with a broken config out | one broken `rasp.toml` in a fixture stops every command, with no way out named | `per_file_config::a_config_that_cannot_be_used_names_the_way_to_leave_its_folder_out` |
| 4. Name the way to leave a file out of a format check | `fmt --check` turns red for a file it did not check, with no way out named | `honest_strict::a_file_that_fails_a_format_check_comes_with_the_way_to_leave_it_out`, `kept_files_checked::a_refused_file_comes_with_the_way_to_leave_it_out` |
| 5. Name the way to leave a SQL file out of the lint check | the same for `rasp lint` with SQL, where `[files] exclude` does not help | `sql_dialects::a_file_that_no_dialect_reads_comes_with_the_way_to_leave_it_out` |
| 6. Name the way to leave a Python file out of the dead code check | the same for `rasp deadcode`, where only `[tool.vulture]` helps | `deadcode_cli::python_that_does_not_parse_comes_with_the_way_to_leave_it_out` |

Each test fails with a build of `main` without the fix and passes with it.

For later releases: `src/agents/parts.rs` holds the hash of the skill of 0.1.6. A release that changes a skill must add the hash of the text before it.

## The next train

`train-67-2` and `train-69` merge without a conflict. Both merged builds give the same exit codes and results as this branch in 68 projects and 6 commands. On the small projects they differ only in the rows below, in the order of the tasks of `rasp run`, and in how a NUL character is printed (``Invalid Character `\x00` ``). The tests of the merged source were not run here. The rows reach the user only when the train lands before the release.

| Command | 0.1.6 | With the train | Verdict and sentence for the release notes |
| --- | --- | --- | --- |
| `rasp fmt` with a `prettier.config.js` that computes its options | runs it with node | exit 2, `rasp fmt runs no code of a project ... let a task in rasp.toml start rasp fmt and use rasp run` | Wanted, **breaking**. "`rasp fmt` runs no code of a project. A config that computes its options works only through `rasp run`, a hook or `rasp ci`. Write it as a plain object to use `rasp fmt` alone." |
| `rasp fmt` with `require: ./lib/cops` in `.rubocop.yml` | exit 0 without RuboCop | exit 2, the same advice, or `allow_unfollowed_settings = true` | Wanted, same sentence. |
| `rasp deadcode --include nope`, `--workspace nope` | exit 0 or 1 | exit 2, names the known ones | Wanted. "A name that does not exist is an error with exit code 2." |
| `rasp hooks run nope` | exit 0 | exit 2 | Wanted, same sentence. A hook that git knows stays at exit 0. |
| `rasp fmt --ignore-path nope` | exit 1 or 0 | exit 2, `does not exist` | Wanted, same sentence. |
| `rasp lint --output-format nope` | exit 1 | exit 2 | Wanted, same sentence. |
| `rasp loc -t Nope` | an empty table | the same and a warning | Wanted. |

## Numbers

| What | Before (`main` at `ca7944c5`) | After |
| --- | --- | --- |
| Projects whose exit code of `check`, `lint`, `fmt --check`, `spell`, `deadcode` or `doctor` was 0 and is not any more | 0 of 69 | 0 of 69 |
| Results that go from exit code 1 to 2 and do not name a way out | 13 of 16 | 0 of 16 |
| Results that differ between the home folder of 0.1.6 and an empty one, 68 projects, 6 commands | | 0 |
| Results of 0.1.6 that differ after the new version ran, 69 projects, 6 commands | 0 | |
| Instructions, `scripts/bench.py count`, 20 commands | | -0.2% to +0.1%, `lint warm` +1.3% (limit 3%) |

`rasp lint` of nvm runs into the time limit of 170 s with both versions, because shellcheck needs more than 5 GB of memory for `nvm.sh`. It is left out of the comparison with the empty home folder.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean. No C compiler for Windows is here, so a stand-in made empty objects for the C parts of dependencies. That is enough for a check, which links nothing.
- All tests of the workspace: 720 programs and the documentation tests. The programs were built with `cargo test --workspace --no-run` and started three at a time by a script, because one after the other takes more than an hour. All pass in the end, after the setup named below.
- The 214 test programs that compare rasp with other tools, once more with those tools set in `RASP_PARITY_*`: all pass but one test, see below.
- As a user that is not root: `honest_files`, `java_closed_files`, `hard_links`, `rust_unchecked`, `scoped_files`, `unsaved_fixes`, `buf_folders`, `linked`, `blocked`, `replace`, `audit_fix`, `ci_import`, `ci_linters`, `clang_tidy_sources`, `daemon`, `dart_parity`, `dart_projects`, `fmt_unchecked`, `hostile_trees`, `ruby_built_in`, `rust_parity`, `sql_safety`, `sql_dialects`, `watch`, the unit tests of `rasp` (1,299) and the seven changed files. All pass but one test, see below.
- The 7 new tests: 30 times each on busy cores, 210 of 210 pass.

## Every test that ever failed, and why

| Test | Why | Now |
| --- | --- | --- |
| `infra_lint::a_variable_for_a_formatter_that_is_built_in_is_named` (new) | the first form of fix 1 noted the variable inside the formatter, which does not run when the result is cached. The fix moved to the place that chooses the files | passes |
| `sql_dialects::a_file_that_no_dialect_reads_comes_with_the_way_to_leave_it_out` (new) | the first form of fix 5 named `[files] exclude`, which `rasp lint` uses only for Python. The message names `.sqlfluffignore` now | passes |
| `audit_fix`: `a_run_that_is_asked_to_stop_puts_the_files_back`, `saves::the_text_from_before_is_never_lost_when_a_build_that_was_stopped_broke_a_page` | the shell had started the tests in the background, where SIGINT is ignored, and they send SIGINT | pass when the signal is not ignored |
| 12 programs `deadcode_*`, `oxlint_parity`, `ruff_parity`, `grep_parity`, `fmt_js_unformatted`, 97 tests | knip and oxlint were not installed, ruff, ripgrep and Prettier had other versions than in `.github/actions/parity-tools` | pass with the versions of that file |
| `grep_parity` (2 tests), `oxlint_parity` (2 tests) in the second run | ripgrep from crates.io was built without PCRE2, oxlint from npm starts through node and prints no program name | pass with PCRE2 and with the program from PyPI |
| `swift_parity::lint_matches_swiftlint_on_every_example` with `RASP_PARITY_SWIFTLINT` set | the SwiftLint here needs SourceKit and finds nothing without it. CI uses `swiftlint-static`. The test fails in the same way with a build of `main` | fails here with that program, passes without the variable |
| `rust_unchecked::rustup_installs_no_toolchain_unless_asked` as a user that is not root | the test holds the path of cargo from the build, which is in the closed folder `/root` | passes as root |
| `hard_links` (5), `rust_unchecked` (65), `daemon` (32) as a user that is not root, first run | that user had no cargo, no downloaded tools and could not write to `target/tmp` | pass, but for the row above |

## What could not be tried

- A `cargo install` from crates.io: the new version is not there yet. The source folders of both versions were installed.
- `rasp doctor update`: the network of this machine does not allow `rasp.pulkit.page`.
- The rules of the `aws` plugin of tflint with 0.1.6: the network does not allow its download.
- macOS and Windows. The changes print text and compare a hash, so they do not depend on the system.
- An editor extension: 0.1.6 had none.
- Deleting `wip-upgrade-path`: the server refuses it with HTTP 403. The branch holds the same commits and an older report, so it can go.

## Decisions

- The brief says a red run must say what to do. Six messages got one sentence each, and no exit code changed.
- `rasp fmt` with a broken config of a tool, such as `.rubocop.yml`, does not get the sentence about `exclude`, because its own message names the remedy.

FIX READY ecdc35fd8b6a219db017d5e5b71b6b40c0ca5e2b
