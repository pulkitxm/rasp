# Java and Kotlin (tag L72)

Work in progress. This file is kept current until the branch is ready.

## What went in

| Branch                                     | Commit                     | Result                               |
| ------------------------------------------ | -------------------------- | ------------------------------------ |
| wip-land-63 (`land-63` does not exist yet) | dd8ae613e, later c3f1cda25 | base; three files with 836f8f262 |
| java-wide                                  | 95f51f048                  | no conflict                          |
| kotlin-wide                                | fe878973a                  | one file, four places                |

## Conflicts and how both sides stay in force

`src/tools/project_formatter.rs`, four places, solved as both reports ask for:

- The state of a build is one `Lane` per language, from kotlin-wide. The formatter found in a parent pom of the local Maven
  repository (`published_parents`) and Prettier (`by_prettier`), both from java-wide, are applied to the Java lane.
- Prettier counts only where the Java lane has no formatter of its own.
- The reader of a ktlint step of Spotless recognised only files that end in `.xml`. Parents in the local Maven repository end in
  `.pom`, so the ktlint step of such a parent was missed. Neither branch could see this alone. Repaired, with a test.

Merge with main ca7944cbe (#1017), four files:

- `src/child.rs`: the signals that a parent ignores (`heeded`, `ignored`) from land-63 and `ignored_signals()` of main, which now
  reads the same list.
- `src/deadcode/python/deps.rs`: the check for too deep nesting stands before both the notebook reader and the module reader.
- `src/fmt/template.rs`: the test of land-63 and `follow_comment` of main both stay.
- `src/keep.rs`: main's `POINTER` and `is_pointer`, with `marked` of land-63, which takes four arguments.

Merge with wip-land-63 836f8f262, which had moved on, three files:

- `src/deadcode/python/deps.rs`: land-63, which checks the depth once for scripts and notebooks.
- `src/quoting.rs`, `src/kept_spaces.rs`: land-63. Both sides had repaired the same findings of clippy.
- `tests/crash_proof.rs`: land-63, which expects an exact count. `tests/refused_threads.rs` and `tests/daemon.rs`: land-63 too, see below.

## Faults and fixes

| Fault                                                                                                                                                                                | Fix                                                                                                                 | Test                                                                                  |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| macOS: the panic hook of ruff was set while other threads ran                                                                                                                        | `listen_for_panics` in rasp-ruff and in `src/fmt/mdx.rs`, called right after `crash::watch()`                       | `tests/audit_pages.rs`, which waits 50 ms where a file must be newer than a run       |
| The ktlint step of a parent in the local Maven repository was missed, and a parent that is not there was named for Java only                                                         | `.pom` files are read as Maven files, and the missing parent is named for Kotlin too                                | `a_spotless_step_of_a_parent_in_the_local_maven_repository_is_followed`               |
| From kotlin-wide: the notes about settings that rasp does not follow were shown on the first run only, a second run that used the cache was silent                                   | The cache key asks for the notes again                                                                              | `what_is_not_followed_is_told_on_every_run`                                           |
| compose-rules: a build that adds its own step to Spotless (`addStep`, `diktat`, `prettier`) had its Kotlin files formatted with ktlint                                               | The files stay as they are and a note names the step                                                                | `another_formatter_that_spotless_runs_keeps_the_kotlin_files`                         |
| compose-destinations, calcite: a raw string that ends in an empty line before `.trimIndent()` made rasp refuse the whole Kotlin file                                                 | ktlint drops that line and so changes the value. rasp keeps the line and formats the rest                           | `an_empty_line_at_the_end_of_a_raw_string_stays`                                      |
| calcite, jmeter: the Checkstyle file was not found when a script sets `configDirectory` from a variable and names the file in it                                                     | `File(rootDir, ..)` in a variable, `configDirectory.get().file(..)` and `folder.resolve(..)` are read               | `lint_finds_a_checkstyle_config_by_its_name_in_the_folder_that_the_build_sets`        |
| hibernate-validator: Checkstyle rules among the resources of a module were not found, nor the suppressions beside them                                                               | They are looked for in `src/main/resources` of the modules that the pom names, when exactly one module has the file | `lint_finds_a_checkstyle_config_among_the_resources_of_a_module`                      |
| nacos, shiro: three settings started the official Checkstyle for every Java file: `SummaryJavadoc.period` set to nothing, the old names of tags (`PARAM_LITERAL`), `Checker.basedir` | Built in. Only a plain text comment filter together with `basedir` still needs the official tool                    | `crates/rasp-java/tests/projects.rs`, with findings of the official 14.5.0 and 11.0.0 |

## Tests that failed at some time

Three tests and one more from main failed on the unfinished merge of land-63 (dd8ae613e), not through this batch:

- `files_fixed_before_the_crash_are_still_counted` asked for `--fix-suggestions` alone, which only oxlint follows since main counts
  fixes truthfully. land-63 has rewritten it with `--fix`, a script and a Kotlin file.
- `a_refused_thread_is_named_by_a_daemon_and_by_what_asks_it` and `check_and_spell_name_the_threads_they_could_not_start` make
  threads fail with `RUST_MIN_STACK`. The threads that check files had a stack of a fixed size, so nothing was refused and `rasp check`
  simply worked. This branch first ran both under a real limit, which does nothing as root. land-63 now gives those threads the stack that
  `RUST_MIN_STACK` asks for, which repairs the cause, so the tests are back in their old form and check as root too.

- `a_spotless_step_of_a_parent_in_the_local_maven_repository_is_followed`: failed on the way, on its second run. It showed the fault of
  the vanished notes above.

In this container, through the container and not through the code, repaired there:

- `growth::fmt_grows_with_the_file` of `tests/hard_inputs` named four cases of TypeScript and Vue as too steep. The release binary
  under test was faulty, not the code: I had built the binary of main and the one of this branch in one target folder, and crates of
  main with the same name and version were taken for this branch. Built in folders of their own, all five tests pass (the chain of 3,300
  members needs 45 million instructions instead of 225 million). The instruction count below comes from binaries built apart as well.
- `files_matches_fd_for_every_flag`: `fd` was not installed. Installed in the version of CI, 10.5.2, and the test passes.
- `fmt_matches_gofmt_on_the_go_tree` and `fmt_matches_gofmt_simplify_on_the_go_tree`: the Go toolchain came without its folder `test`.
  Added from the sources of 1.27.5, and both pass.
- The first build of the tests was killed for want of memory; with three jobs it goes through.
- The limit of 60 minutes for one run ended the first whole run after 7,735 of 9,860 tests, because CI shares them among three machines. The rest ran on
  its own and passed.

## What was tested

- **The whole workspace** with the parity tools as in CI (`cargo nextest run --workspace --locked`, without the vendored oxc crates, as CI does): all
  9,860 tests pass, in two runs, see above.
- **Test names.** Nothing is missing from wip-land-63 (11,700 names), java-wide and kotlin-wide. Of main ca7944cbe 42 are missing, all
  taken out by 769de22ea inside land-63: they tested how rasp starts the ktlint and google-java-format jars, which it no longer does.
- **New and changed tests**, 34, and all of `tests/audit_pages.rs`, 68 together: 30 runs on idle and 30 on busy cores (a release build and three busy
  loops beside them), no failure in any.
- **As a user that is not root**, 30 test binaries that take a permission away, among them `honest_files` (26 passed), `refused_threads`, `daemon`,
  `watch`, `unchecked_files`, `kotlin_files`, `java_closed_files`, `jvm_left_files`: pass, the
  nine that concern refused threads, closed files and Cargo once more after the last merge. Two tests cannot run as another user in this
  container: `a_disk_with_little_room_leaves_the_old_or_the_new_text` mounts a small disk, and
  `rustup_installs_no_toolchain_unless_asked` runs the Cargo it was built with, which lies in root's home. Both pass as root. On the first
  try more tests failed for want of the set-up: the user could not reach Cargo, `target/tmp` or the certificates. With these in reach
  they pass, and no code was changed for them.

- **CI steps on this branch, all without a finding**: `cargo fmt --all --check`, all four clippy runs, `scripts/clippy-elsewhere.py` for Windows and macOS,
  `cargo check --all-targets --target x86_64-pc-windows-msvc` (with the stand-in for the C compiler that `clippy-elsewhere.py` uses, because this container has no MSVC), the 1,169 tests of
  `--no-default-features --bin rasp`, the CSS parser (8), the Markdown formatter (74), documentation tests, `eval` tests, the scripts for test parts, licenses and versions, spelling with typos 1.53.0,
  `cargo package --workspace --no-verify`, `rasp --deny-warnings` and `rasp fmt --check` on this repository, the site build (262 pages).

## What could not be tested

- macOS and Windows: only clippy and the type check ran for them. The repair of the panic hook on macOS follows from the code.
- The packages are built but not compiled again from their archives (`cargo package` without `--no-verify` as in CI).
- `cargo deny`, the coverage job, the Docker images and the installers: CI runs them.

## Survey of public projects

71 public projects with Java or Kotlin code, none of them named in either report, among them iceberg, caffeine, nacos, Sentinel, zuul,
eureka, calcite, jmeter, curator, shiro, hibernate-validator, oshi, zxing, AntennaPod, testcontainers, opentelemetry-java, joda-time,
kotlinx-atomicfu, kotlinx-kover, tivi, haze, accompanist, sunflower, epoxy, leakcanary, okio, picasso, zipline, lottie-android.

- **A second run.** `rasp check` and `rasp lint` changed no file. `rasp fmt` twice and `rasp lint --fix` twice: the second run
  changed nothing in any project, also not after `rasp lint --fix` on the files as they were cloned, which touched no Java file. In one project `lint --fix` changed a file after `fmt`: a tracked `node_modules/.../build.gradle.kts` in ort.
  `fmt` leaves `node_modules` out, `lint` checks tracked Java, Kotlin and shell files there. That was so before this batch.
- **Java, google-java-format 2.0.0**, 44,124 files, written by both. Every file that differs has a comment that the official tool moves
  again on its own second run, where rasp writes the settled text; or has a NUL byte (one file of commons-text); or lies in a folder that
  rasp leaves out by default (`third_party`, `build`); or has a `{@code` comment that DIVERGENCES.md describes (one file of zxing).
- **Java in the versions of the projects.** iceberg sets 1.22.0 through Spotless, and its files are what 1.22.0 writes. rasp changes
  1,149 of the 6,221 files, and with 2.0.0 and the switches that Spotless passes no file differs. So the whole difference is the
  version: 2.0.0 keeps a lambda on the line of its call. sqlite-jdbc sets 1.11.0 with AOSP: next to 2.0.0 the only difference is the
  order of imports, which Spotless sorts in Google order unless `reorderImports` is set. The documentation now says that rasp follows
  2.0.0 whatever version a build sets.
- **Meaning, Java.** The syntax trees of the JDK's own parser, before and after `rasp fmt`, are equal for all 44,124 files, apart from
  needless semicolons and the order of imports and imports that nothing uses.
- **Meaning, Kotlin.** Checked without ktlint: three libraries compiled with kotlinc 2.3.0 before and after `rasp fmt` with the default
  style. konform (35 files): all 68 classes equal. The shark modules of leakcanary (64 files, 63 formatted): 183 classes, three differ by a `nop`
  for the debugger. The generator of compose-destinations (72 files, 70 formatted): 132 classes, 129 equal; two take another jump or a local
  in place of `dup` for the same result, and in one a string before `.trimMargin()` has its closing quotes on a line of their own, which
  `trimMargin` drops. kotlin-result needs preview features of the compiler and was not compiled.
- **Kotlin, ktlint 2.0.0**, 44 projects, 192,867 findings: none missing, none extra (tivi has 12 below `thirdparty`, which rasp leaves
  out by default). 130 files are formatted otherwise than ktlint does. For each of them the engine without the safety checks writes
  exactly the bytes of ktlint, so each one is a rule for safety that PARITY.md names: values of raw strings, `toString()`, comments.
- **Kotlin in the versions of the projects** (zipline and konform 1.8.0, tivi 1.3.1, picasso 1.2.1, haze 1.0.1, accompanist 0.45.2,
  sunflower 0.46.1, epoxy 0.42.1): the findings differ only by rules that came or changed later, such as `when-entry-bracing`,
  `blank-line-between-when-conditions` and `function-expression-body`, and before 1.0 by most of the wrapping rules. Since the output
  is that of 2.0.0, every such difference is one between ktlint and itself.
- **Checkstyle with the rules file of each project.** Exact next to 14.5.0 for shiro, opentelemetry-java, metrics, testcontainers, oshi,
  commons-codec, commons-compress, commons-text, jmeter, zxing, AntennaPod and calcite (1,244 of 1,244 findings, without the rule
  `JavadocStyle` that 14.5.0 no longer has). Next to the older version of the project, AntennaPod has 17 and nacos 7 more
  findings of `VariableDeclarationUsageDistance`, zxing 3 and calcite 1,032: 14.5.0 reports the same ones. The rules file of
  compile-testing, from 2013, loads in no version tried from 8.28 to 14.5.0; rasp says so too.
- **Files that stay as they are because no tool reads them:** test data with broken Kotlin in ort, and a `settings.gradle.kts` in kover with an `import` below
  code. ktlint refuses the same files.
- atomicfu says `2 files could not be formatted` and names one. Both counts are right: the README beside the broken `package.json` cannot
  get its settings from it, so one cause stops two files.
- **Told, but not followed:** Checkstyle rules in a parent pom that is not in the repository (mapstruct), `exclude` in a build for one
  module, detekt, `licenseHeader`, and a parent pom that is not in the local Maven repository (commons).

## Programs of others that rasp still starts

Downloaded by rasp when a file needs them:

| Program                                              | For                                                                                                                                                             | Command              | To build it in                                                                                  |
| ---------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------- | ----------------------------------------------------------------------------------------------- |
| Checkstyle 14.5.0, jar, with the Java of the machine | Java, only when the rules file has a rule or a property that rasp lacks, such as a class or an XPath rule of the project, or a file uses a newer word as a name | `lint`               | an XPath engine over the tree of Checkstyle; classes of a project can never be built in         |
| PMD 7.30.0, jar, with the Java of the machine        | Java with `engine = "pmd"`, only for rule sets outside the built-in ones and files of an old Java                                                               | `lint`               | the XPath 3.1 rules and the type resolution of PMD against the class path                       |
| clang-tidy 23.1.7                                    | C and C++                                                                                                                                                       | `lint`, `lint --fix` | a C++ front end with templates and macros; not worth it, keep                                   |
| lychee 0.24.2                                        | links in Markdown                                                                                                                                               | `lint`               | an HTTP client with retries, limits per host and fragments; small enough for a batch of its own |
| mago 1.66.3                                          | PHP rules                                                                                                                                                       | `lint`, `lint --fix` | the linter crates of mago, as its formatter already is                                          |
| shfmt 3.15.0                                         | shell                                                                                                                                                           | `fmt`, `lint --fix`  | a port of the printer and parser of mvdan/sh from Go                                            |
| ShellCheck 0.12.0                                    | shell                                                                                                                                                           | `lint`, `lint --fix` | a port of about 400 checks from Haskell                                                         |

From the machine, never downloaded:

| Program                   | For                                       | Command              | To build it in                                        |
| ------------------------- | ----------------------------------------- | -------------------- | ----------------------------------------------------- |
| Cargo with Clippy         | Rust                                      | `lint`, `lint --fix` | not possible, Clippy is a part of the compiler        |
| `go vet`                  | Go                                        | `lint`               | the type checker of Go                                |
| `dart`                    | Dart, for rules that need types           | `lint`               | the analyzer of Dart                                  |
| RuboCop with Ruby         | Ruby, for cops of gems and of the project | `lint`, `lint --fix` | the cops of the gems; those of a project can never be |
| TFLint, Terraform, Buf    | only when a variable names them           | `lint`               | built in already                                      |
| Lighthouse with a browser | pages                                     | `audit`              | a browser; not possible                               |
| `git`, `xcrun` on macOS   | changed files and hooks; the SDK for C    | all                  | reading the index and packs of git; the SDK never     |

Java and Kotlin need no download any more for `fmt`, and for `lint` only in the two cases above. In the survey rasp fetched lychee, ShellCheck,
shfmt, clang-tidy and mago for other files of the projects, and no jar.

## The other batches, merged in a scratch worktree

Each was merged into this branch alone, with git's own merge. Files not named merge without help. The batches moved on while this one was
built. They were merged once more at the commits named here: the same files conflict as at the commits first described, only that wip-land-67 adds `site/src/data/guides/check.ts` (both sides) and drops seven that train-67-2 had. `WORK-REPORT.md` conflicts everywhere and belongs to no merge.
Where a batch holds main as a merge of its own, `src/process_tree.rs` and `src/child/numbers_tests.rs` conflict only because git finds
two common ancestors: this branch has `is_a_child` visible to the crate and `ask_to_end` with the signal as an argument; keep both, they contain what the other side has.

**wip-land-71 (3b8ada48b)**

- `src/tools/java.rs`, `src/tools/kotlin.rs`, `tests/fmt_java_batches.rs`: 71 repairs how paths are passed to google-java-format and ktlint on
  the JVM. That code is gone here; take this side and drop the test file, whose tests ask for a jar. The fault it covers was tried on this branch:
  a broken `b:3.java`, a broken file with a line break in its name and a broken `k:2.kt` are each named, and the files beside them are formatted.
- `src/tools/mod.rs`: `format_each` of 71 with its `Crashed`; `format_groups` goes, nothing calls it. In `lint` keep `files_of_fixers` and ask
  `if fix || options.diff`.
- `src/cli.rs`: `start_threads` first, then `oxlint::invocation`; the run of oxlint is
  `let code = crash::once("oxlint", || Ok(setup.settle(oxlint::run(script)?)))?;` followed by the question of 71 about `--diff`. `src/cli/again.rs`: `oxlint::invocation(&script_args(..))`.
- `src/fmt/discover.rs`: `merge_biome(&mut merged, read_biome(&parent_path, read, notes)?)` with the `else` of this side, and `merge_biome` for the value too.
- `src/fmt/mod.rs`: `resolve_file` with the closing bracket of this side.
- `tests/fmt_cache.rs`: both blocks. `rasp.toml`, `fmt.ts`, `lint.ts`, `languages.astro`: long lines, both additions.

**wip-land-70 (c80fe5d3f)**

- `crates/rasp-write/src/workers.rs`: the pool of this side, started through `stack::start`, already chooses the stack; of 70 keep only the larger stack as the first size to try.
- `src/python.rs`, `src/cli.rs`: `overrides` takes `&tree, &own` of 70 and returns the third value `walked` of this side; `refuse_sources_with` stands before `Hooks` with `shown`.
- `src/deadcode/python/deps.rs`: `python_too_deep` first, then the reader of 70, which names a notebook it cannot read.
- `src/deadcode/js/named.rs`: both sides add a file of this name with other content. Rename the one of 70, for example to `named_files.rs`, with its `pub(crate) mod`.
- `src/hooks/migrate.rs`: `map_tool` and `read` are `pub(super)`, `LintStaged` keeps its arguments and goes to `super::lint_staged::call`; from 70 the
  chained commands, the broken link, `stands_alone` and `migration.note`.
- `src/ruff_excludes.rs`, `src/tools/lint_cache.rs`, `src/tools/rubocop.rs`: additions side by side; `lint.ts`: both sentences.

**land-69 (cbbf51764)**

- `crates/rasp-oxc-linter/src/{lib,service/mod}.rs`, `src/oxlint.rs`: two ways to leave a deeply nested script out, `refuse_scripts_with` here and `leave_files_with` there. Keep both exports; the
  guard of this side runs first and stops a script earlier when the stack is small.
- `src/fmt/depth.rs`: `Script` gets the fields of both sides, and `most` replaces `MAX_NESTING` where the walk ends.
- `crates/rasp-write/src/names.rs`: the list of names in `use` from both. `workers.rs`: as with 70.
- `src/cli.rs`: `names_first` around the arguments, then `project_code::refuse()` for `fmt`. `src/tools/golang.rs`: `stay_with_this_go(&mut command)` before the arguments.
- `src/fmt/mod.rs`, `lint.ts`, `languages.astro`: both.

**land-68 (99254c32d)**

- `crates/rasp-oxc-formatter-markdown`: `parse_source` of 68 (labels of formulas) calls `parse_with_attributes` of this side, and
  `settle_tag_lines` has to call `parse_source`; `mod generate` and `mod math_labels`; `content_column` of this side with `usize::from(padding.max(1))`.
- `src/deadcode/js/{config,mod,parse}.rs`, `src/deadcode/mod.rs`: both sides name settings of Knip that are not followed, `unread` here and `notes` there. Keep one list: `notes` of 68
  with the names that `unread` and `depcheck::left_unread` add, or a setting is told twice.
- `src/engine.rs`: the map of suppressions by line of this side, filled with the rule of 68 for the end of a comment and its `is_everything` as `every_rule`.
- `src/cli.rs`: `name_every_file`, then the question whether a range has one file. `src/tools/kotlin.rs`: this side. `src/tools/php.rs`, `languages.astro`: both.

**wip-land-67 (bcba41189), before that train-67-2 (0b970b23c)**

- All of 68 and 69 above, since it contains the same work, and besides:
- `src/tools/kotlin.rs`: the search for Java by `RASP_JAVA` is taken with `variables::path`; the code of the ktlint jar goes. `fix(root, files)` counts problems: `correctable` has to ask
  `rasp_kotlin::lint` of this side for the findings that can be fixed.
- `src/tools/mod.rs`: the counts of problems from the train go into `save_among` of this side, beside `saved_before`; `files_of_fixers` keeps the files and `problems` the fixes.
- `src/agents/{commands,mcp,mcp_server}.rs`: `apart` starts `fix` in a process of its own, with `dry_run` and `unknown_argument` of the train checked before it; the answer has `diff` of the train and the short `failed` list for `check`.
- `src/child.rs`: sessions carry their time (`end_sessions(&ids, time)`), leftovers are read with `held_within` and removed with `remove`, which also takes folders.
- `src/main.rs`, `src/hooks/mod.rs`, `src/python.rs`, `Cargo.toml` (`pthread` for nix, `event` for rustix), `_typos.toml`: both. `tests/rustfmt_parity.rs`: the condition by words from the train with the comparison of paths of this side.

**wip-land-65 (9661a00fe)**, the largest: it changes how every file is read.

- The rule for all of `src/tools/{checkstyle_compat,checkstyle_config,docker,java,java_inputs,project_formatter,php,rubocop,rustfmt,rust_scope,sql*}.rs`, `src/jvm_package.rs`, `src/loc/mod.rs`:
  keep the code of this side and replace its reads by `rasp_write::own_text`, `own_utf8`, `own_folder`, `is_there` and `list` of 65. New files of this batch, `src/tools/spotless_ktlint.rs` and `src/tools/plugin_pom.rs`,
  read with `read_to_string` and `read_dir` and need the same. The local Maven repository is outside the project, so `published_parent` must keep a plain read.
- `src/tools/project_formatter.rs`: `Build` gets `unread: Option<PathBuf>` of 65 beside the lanes, `read_scripts` fills it when a script exists and cannot be read, and `java_steps`, `kotlin_by_ktlint` ask it when a lane has no
  formatter. `BUILDS` moves out of `build_of` with the value `Arc<Build>`, for `forget_builds`.
- `src/fmt/external_cache.rs`, `src/fmt/mod.rs`: `Known` of 65 carries the content, `Group::found` wraps the lookups; the settings of a Dart file (`settings_of`) and `still_hold` of this side stay as conditions before `keep`. Java and Kotlin are built in
  here, so `takes_longer_than_its_key` names only shfmt.
- `crates/rasp-write/src/workers.rs`: `threads_that_fit` of 65 chooses the number, `stack::start` of this side the size.
- `src/main.rs`: `reserve_no_space` first, then `crash::watch()` and the two `listen_for_panics`. `src/tools/lint_cache.rs`: `inputs.quiet.later()` in the loop of this side.
- `Cargo.toml` files: `rasp-crash` and `rasp-write` both; build `Cargo.lock` again with `cargo metadata`. `tests/few_open_files.rs`, `tests/daemon.rs`: both.
- Smaller places: `crates/rasp-ruff/src/recall.rs`, `src/cache.rs`, `src/skipped.rs`: the functions of 65, and `warn` of this side stays. `crates/rasp-write/src/lib.rs`: the exports of both.
  `src/doctor/engines.rs`: this side reads the failures that ruff prints, keep it. `src/lsp/worker.rs`: the read of 65, with `is_external(job)` of this side.
  `src/oxlint.rs`: `may_restart(false)`, then `can_start`; `too_deep` and the two functions of 65. `src/tools/cfamily.rs`: 65 stores all results at the end; it has to go through
  `store_unchanged` there, or a file that changed meanwhile is stored with the wrong findings. `src/tools/threads.rs`: the count of 65. `src/tools/tool_key.rs`: both lists in `use`.

**land-66 (6929a38bb)**: main holds it as ca7944cbe. The five files are those of the merge with main above, solved in the same way.

**wip-land-73 (adc7ec307)**, not on the list of the task, but on its way:

- `src/tools/kotlin.rs`, `tests/ktlint_internal_error.rs`: they explain a failure inside the ktlint jar and look for Java. This side; no jar runs here any more. If `rasp doctor` or another part of 73
  asks `java_version`, move it to a file of its own.
- `src/tools/rust/trouble.rs`: `reason_of_a_crash` of this side, with the sections of 73 inside it. `src/tools/rubocop.rs`: huge files alone from 73, with `patience` of this side.
- `src/child.rs`: `stop_if_rasp_ends` and the note about heavy tools. `src/fmt/mod.rs`: `engine::name_skip` with the question of 73 about missing formatters.
- `src/fmt/server_tags.rs`, `src/fmt/template.rs`: both sides change how tags in scripts are found; the expression of 73 also covers comments. Run the tests of both after the merge.
- `src/oxlint.rs`, `crates/rasp-oxc-linter`: as with 69.

wip-land-74 (6e9da22d8) and wip-land-75 (7d904b946) hold the batches above and conflict in the same files, and besides in `src/tools/java.rs` and
`tests/fmt_java_batches.rs`, where the rule of 71 applies. They were compared by their list of files only.
