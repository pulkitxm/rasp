# Java and Kotlin (tag L72)

## What went in

| Branch                           | Commit                                                                                                               | Result                                                                     |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| land-63, before that wip-land-63 | dd8ae613e, later dbc3b9038, then e362d563a and 958ad93f1, last land-63 itself, d4f6b4dd1, which holds main 264a1e07d | base; three files with 836f8f262, one with c34739b3c, three with 5c0d3a3a1 |
| java-wide                        | 95f51f048                                                                                                            | no conflict                                                                |
| kotlin-wide                      | fe878973a                                                                                                            | one file, four places                                                      |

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

Merge with wip-land-63 c34739b3c, which brings main 6d9502287 (#1034, the content of 67, 68 and 69):

- land-63 and this branch had both merged main 6d9502287, file by file the same way. The merge of land-63 was taken, so that both branches hold one
  wording. `src/fmt/mod.rs` was the only conflict left.
- `src/tools/jvm.rs`: main repairs the search for Java in the old `kotlin.rs`: a `RASP_JAVA` that does not run as Java is named, and rasp does not
  silently take another Java. That repair is in force here.
- Main counts problems and not files after `--fix`. For Kotlin the count is what rasp's own ktlint rules can correct in the files it wrote.
- Engine: the markers of a line are read once, with the rules of main for the end of a comment, and
  `ignore_comments_are_read_like_the_old_parser_did` compares 40,000 texts with the plain reader of main.

Merge with wip-land-63 5c0d3a3a1, three files, land-63 in all of them:

- `src/fmt/mdx.rs`, `src/fmt/mod.rs`: land-63 now sets both panic hooks itself, in `crash::watch()` before any other thread starts. This batch had
  done the same with a function named `listen_for_panics`, which is out again, as the task asks for when land-63 has the repair.
- `tests/lint_fix_counts.rs`: both sides had rewritten `a_fix_of_ktlint_counts_what_it_corrected`, whose stand-in for the ktlint jar nothing starts any more.

Later merges with wip-land-63: feda15106 without a conflict, and dbc3b9038, which brings main 9266c924f (#1046, the content of 68), without a conflict either.

Merge with main 4678f0d3a (#1051, the content of train-70) and with wip-land-63 e362d563a, which had merged the same main:

- This branch had solved the 16 files on its own first. Land-63 had done the same in the same sense, so its wording was taken in every file where both differed: `src/hooks/lint_staged.rs`,
  `src/hooks/migrate.rs`, `src/schema/mod.rs`, `src/ruff_excludes.rs`, `src/deadcode`, `tests/hooks.rs`. The difference between the two branches is now Java and Kotlin alone.
- `src/tools/lint_cache.rs`: both, since the settings of ktlint in the key of the cache come from this batch.
- `rasp hooks migrate`: the tables of options, the globs and the broken links of main, the configs that land-63 reads. A hook whose lint-staged setup cannot be carried over whole keeps its call.
- `src/tools/rubocop.rs`: `rubocop_only_asked.rb` of main runs in the chunks of land-63. `src/schema/mod.rs`: files that could not be read and files whose check crashed both count as failed.

Merge with wip-land-63 958ad93f1: two commits that change tests alone, no conflict. Its next commit, 763f1eb8c, only adds a note.

Merge with main 264a1e07d (#1056, the content of train-75), solved here first, 23 files. land-63 did the same afterwards, see below:

- shfmt is a part of rasp now, as google-java-format and ktlint are here. So `rasp fmt` starts one program at most, an installed RuboCop. `BATCHED` in `src/tools/mod.rs` holds RuboCop alone; the batches for
  shfmt, for the JVM and `src/tools/mirror.rs` with its three tests are gone, since nothing calls them.
- Tests that ask how rasp downloads, starts, stops or blames a formatter had moved on main from shfmt to google-java-format and ktlint, and in land-63 from those to shfmt. Neither is started any more. They ask the same questions with
  RuboCop, ShellCheck and Checkstyle now: `tool_downloads`, `shared_format_runs`, `fmt_second_run`, `fmt_stuck_file`, `child_killed_early`, `child_limits`, `honest_formatters`, `missing_tools`, `tool_failures`,
  `unprepared_system`, one test of `lsp`.
- `src/tools/mod.rs`: `add_fixed` and `Tally` of main with the count of files that a crashed run had written (`written_fixes`), then `remove_unused_locals`. `told_once` is a function of its own for the limit on lines.
- `src/engine.rs`: `suppressed` of main with the map `Suppressions` of this side. `src/tools/proto.rs`: `rasp_crash::working`, then the files that main shows to buf. `src/tools/shell_scripts.rs`: `crash::folder`, then `copy_settings`.
  `src/tools/rubocop.rs`: the chunks of this side with `keep_script` of main. `src/watch/depends.rs`: scripts of main and Java of this side.
- `crates/rasp-oxc-formatter/src/formatter/context/mod.rs`: both new fields. `crates/rasp-oxc-formatter-yaml`: main opened the parser to the crate, the scanner stays inside.
- The guides: both additions, merged word by word, and what they say about programs that `rasp fmt` starts follows train-76.

Merge with land-63 d4f6b4dd1, its last state, which had merged the same main 264a1e07d. 18 files, land-63 in 14 of them, so that the difference between the two branches is Java and Kotlin again. This side stays in:

- `tests/tool_failures.rs`: both, the new test of land-63 that three files are formatted without any tool, and the one that names a missing RuboCop.
- `tests/infra_lint.rs` and `note_replaced` in `src/tools/mod.rs`: `RASP_GOOGLE_JAVA_FORMAT_JAR` is named too, and a variable that is set to nothing counts as not set, as everywhere else.
- `THIRD-PARTY.md`: land-63 lost the column with the notices in this merge. Main has it, and it is in here.
- `site/src/data/guides/fmt.ts` and `site/src/pages/docs/performance.astro`: one sentence each still said that shfmt and others are downloaded programs. Everything else is worded as in land-63.
- `crates/rasp-oxc-formatter-yaml/src/yaml_parser/mod.rs`: main made the module public for its reader of scripts, which made the scanner public as well, and clippy then asks for an `# Errors` section. The scanner stays inside the crate here.

## Faults and fixes

| Fault                                                                                                                                                                                                                                                                 | Fix                                                                                                                                                                                    | Test                                                                                  |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| macOS: the panic hook of ruff was set while other threads ran                                                                                                                                                                                                         | In land-63 since 5c0d3a3a1 (`place_panic_hook`). From this batch: the waits in the test                                                                                                | `tests/audit_pages.rs`, which waits 50 ms where a file must be newer than a run       |
| The ktlint step of a parent in the local Maven repository was missed, and a parent that is not there was named for Java only                                                                                                                                          | `.pom` files are read as Maven files, and the missing parent is named for Kotlin too                                                                                                   | `a_spotless_step_of_a_parent_in_the_local_maven_repository_is_followed`               |
| From kotlin-wide: the notes about settings that rasp does not follow were shown on the first run only, a second run that used the cache was silent                                                                                                                    | The cache key asks for the notes again                                                                                                                                                 | `what_is_not_followed_is_told_on_every_run`                                           |
| compose-rules: a build that adds its own step to Spotless (`addStep`, `diktat`, `prettier`) had its Kotlin files formatted with ktlint                                                                                                                                | The files stay as they are and a note names the step                                                                                                                                   | `another_formatter_that_spotless_runs_keeps_the_kotlin_files`                         |
| compose-destinations, calcite: a raw string that ends in an empty line before `.trimIndent()` made rasp refuse the whole Kotlin file                                                                                                                                  | ktlint drops that line and so changes the value. rasp keeps the line and formats the rest                                                                                              | `an_empty_line_at_the_end_of_a_raw_string_stays`                                      |
| calcite, jmeter: the Checkstyle file was not found when a script sets `configDirectory` from a variable and names the file in it                                                                                                                                      | `File(rootDir, ..)` in a variable, `configDirectory.get().file(..)` and `folder.resolve(..)` are read                                                                                  | `lint_finds_a_checkstyle_config_by_its_name_in_the_folder_that_the_build_sets`        |
| hibernate-validator: Checkstyle rules among the resources of a module were not found, nor the suppressions beside them                                                                                                                                                | They are looked for in `src/main/resources` of the modules that the pom names, when exactly one module has the file                                                                    | `lint_finds_a_checkstyle_config_among_the_resources_of_a_module`                      |
| nacos, shiro: three settings started the official Checkstyle for every Java file: `SummaryJavadoc.period` set to nothing, the old names of tags (`PARAM_LITERAL`), `Checker.basedir`                                                                                  | Built in. Only a plain text comment filter together with `basedir` still needs the official tool                                                                                       | `crates/rasp-java/tests/projects.rs`, with findings of the official 14.5.0 and 11.0.0 |
| Seen here in the instruction count against main 9266c924f: `rasp deadcode` for JavaScript needed 11.4% more instructions and `rasp watch` 4.0%, because patterns of land-63 about build settings, task folders and coverage were compiled for projects that have none | Repaired here and, at the same time and in the same way, in land-63 (b21df47a4). Its version is in force, which compares every name with one star without an expression. Numbers below | `one_star_matches_like_its_expression`                                                |
| Seen in the merge with 264a1e07d: main says `RASP_SHFMT has no effect` when a variable names a program that rasp replaced. `RASP_GOOGLE_JAVA_FORMAT`, `RASP_GOOGLE_JAVA_FORMAT_JAR` and `RASP_KTLINT` were ignored in silence                                         | Named the same way, for `fmt` and for `lint`                                                                                                                                           | `a_variable_for_a_formatter_that_is_built_in_is_named`                                |

## Speed

Instructions, counted by `scripts/bench.py count` as in CI, main 264a1e07d against this branch. No command needs more than 3% more, the largest increase is 1.8%.

| Command          | main        | this branch | change |
| ---------------- | ----------- | ----------- | ------ |
| start            | 2,147,001   | 2,161,717   | +0.7%  |
| check cold       | 48,425,916  | 47,943,292  | -1.0%  |
| check warm       | 28,890,289  | 29,046,071  | +0.5%  |
| fmt cold         | 380,440,946 | 374,807,080 | -1.5%  |
| fmt warm         | 40,884,095  | 36,153,692  | -11.6% |
| fmt rust         | 33,531,866  | 34,100,089  | +1.7%  |
| lint cold        | 186,609,175 | 184,415,996 | -1.2%  |
| lint warm        | 57,795,333  | 57,596,979  | -0.3%  |
| spell cold       | 309,345,816 | 309,575,375 | +0.1%  |
| spell warm       | 209,039,960 | 209,185,563 | +0.1%  |
| grep             | 12,144,375  | 12,161,141  | +0.1%  |
| files            | 14,432,596  | 14,437,189  | +0.0%  |
| loc              | 22,257,151  | 22,392,641  | +0.6%  |
| lint             | 164,097,712 | 164,346,576 | +0.2%  |
| lint one         | 4,383,957   | 4,461,260   | +1.8%  |
| long line        | 158,683,504 | 158,641,923 | -0.0%  |
| python lint cold | 586,562,604 | 569,599,137 | -2.9%  |
| python lint warm | 20,329,643  | 20,420,077  | +0.4%  |
| python fmt cold  | 717,985,176 | 710,036,011 | -1.1%  |
| python fmt warm  | 15,861,795  | 15,783,492  | -0.5%  |
| deadcode js      | 110,629,116 | 110,584,786 | -0.0%  |
| deadcode python  | 112,247,909 | 112,195,944 | -0.0%  |
| audit web        | 16,003,309  | 16,018,684  | +0.1%  |
| i18n check       | 92,451,688  | 92,452,281  | +0.0%  |
| schema check     | 31,320,101  | 31,295,607  | -0.1%  |
| run warm         | 45,851,705  | 45,863,623  | +0.0%  |
| plan             | 45,759,566  | 45,783,789  | +0.1%  |
| ci import        | 58,467,967  | 58,575,796  | +0.2%  |
| doctor           | 49,940,549  | 50,076,453  | +0.3%  |
| watch            | 424,443,856 | 426,674,620 | +0.5%  |
| binary bytes     | 166,364,120 | 176,495,288 | +6.1%  |

The program is 6.1% larger. Files that are hard to format (`tests/hard_inputs`, five growth tests with the release binary) stay within their limits.

## Tests that failed at some time

Three tests and one more from main failed on the unfinished merge of land-63 (dd8ae613e), not through this batch:

- `files_fixed_before_the_crash_are_still_counted` asked for `--fix-suggestions` alone, which only oxlint follows since main counts
  fixes truthfully. land-63 has rewritten it with `--fix`, a script and a Kotlin file.
- `a_refused_thread_is_named_by_a_daemon_and_by_what_asks_it` and `check_and_spell_name_the_threads_they_could_not_start` make
  threads fail with `RUST_MIN_STACK`. The threads that check files had a stack of a fixed size, so nothing was refused and `rasp check`
  simply worked. This branch first ran both under a real limit, which does nothing as root. land-63 now gives those threads the stack that
  `RUST_MIN_STACK` asks for, which repairs the cause, so the tests are back in their old form and check as root too.

After the later merges with main, repaired by land-63 and in force here:

- `an_mcp_check_of_changed_files_in_a_folder_writes_nothing`, `a_server_that_is_ended_leaves_no_task_running`, `a_fix_of_ktlint_counts_what_it_corrected`: the content of main 6d9502287
  met rasp's own ktlint and the new way to start threads. Repaired in 5c0d3a3a1.
- `an_empty_comment_in_a_chain_may_go`: main and land-63 asked for opposite results. Land-63 follows main.
- `a_file_of_endless_nesting_ends_no_run`: the message about a Biome config, and a script that is nested too deep now counts as not checked, exit 2, as on main. Repaired in feda15106 and 04389ff30.
- `a_config_named_in_the_options_file_replaces_the_config_of_the_folder` and `the_options_file_of_a_project_applies_and_a_change_to_it_is_seen`: options of RuboCop that load code are not
  followed without trust, and the test looked for a message on the wrong stream. Repaired in land-63.

- `a_module_left_out_of_formatting_stays_left_out_under_every_limit`: with few open files allowed it wanted all files or none, but rasp had formatted one and named the other as failed, which is right. land-63 checks both
  now, file by file (e2eec45a3).
- `every_test_program_that_sends_a_signal_can_do_so_in_the_background`: a new check of main found three crash tests of land-63 that did not make sure that signals are heard. Repaired in 958ad93f1.

After the merge with main 264a1e07d, ten tests, all for one reason: they used google-java-format or ktlint as a program that rasp downloads and starts, see the merge above. Nine are `a_wrong_download_is_tried_once_for_all_files`,
`two_runs_at_once_download_a_tool_once`, `a_home_that_holds_tools_leaves_the_temporary_folder_empty`, `a_home_that_cannot_hold_tools_uses_the_temporary_folder`, `a_tool_without_its_loader_is_named_and_fails_the_run`,
`an_empty_tools_folder_variable_counts_as_unset`, `the_first_process_of_a_container_stops_during_a_download`, `a_file_that_ends_its_formatter_costs_only_itself` and `a_comment_in_another_config_formats_the_files_again`,
the tenth is `a_formatter_that_is_not_installed_is_named_as_missing`. `many_files_share_the_runs_of_a_formatter` had passed without checking anything, since no start is fewer than 60. All ask with programs that are still started.

One of this batch:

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
- The first build of the tests was killed for want of memory; with three jobs it goes through. One later build ended because the disk was full, and passed after old build folders were deleted.
- The limit of 60 minutes for one run ended the first whole run after 7,735 of 9,860 tests, because CI shares them among three machines. The rest ran on
  its own and passed.

## What was tested

- **The whole workspace** with the parity tools as in CI (`cargo nextest run --workspace --locked`, without the vendored oxc crates, as CI does), in three parts, on the commit before this
  report: 3,598 + 3,464 + 3,547 = 10,609 tests, all pass.
- **Test names.** Nothing is missing from land-63 (11,630 names here). Of java-wide and kotlin-wide six are missing, all through #1056: two about batches of shfmt, which main took out, three of `mirror.rs`, which nothing uses
  any more, and `fmt_names_the_formatter_that_could_not_be_installed`, which asks for RuboCop now and is called `fmt_names_the_formatter_that_is_not_installed`. Of main 42 are missing, the same 42 as in land-63: they tested how rasp
  starts the ktlint and google-java-format jars, which it no longer does, or have another name there.
- **New and changed tests**, 154 with those that the last merges changed, among them all of `tests/audit_pages.rs`: 30 runs on idle and 30 on busy cores (two release builds beside them), no failure in any. The merge
  with land-63 then reworded some of them; @REP@
- **As a user that is not root**, 38 test binaries that take a permission away, among them `honest_files` (27 passed), `refused_threads`, `daemon`, `watch`, `unchecked_files`, `kotlin_files`, `java_closed_files`,
  `jvm_left_files`: 1,167 tests pass. Two more passed as soon as that user could read the certificates of this container, which lie in root's home. Two cannot run as another user here:
  `a_disk_with_little_room_leaves_the_old_or_the_new_text` mounts a small disk, and `rustup_installs_no_toolchain_unless_asked` runs the Cargo it was built with, which lies in root's home. Both pass as root.
- **Fuzzing and other versions**: `tests/fuzz_fmt.rs` with 400 cases for each of its 24 tests, 344 tests of Ruby with the older RuboCop, and `tests/crash_proof.rs` with a build that ends at a panic (56): pass.
- **The survey once more with the release binary after #1056**: `rasp fmt` twice on all 71 projects. The second run changed nothing, nothing crashed and not one program was downloaded.

- **CI steps on this branch, all without a finding**: `cargo fmt --all --check`, all four clippy runs, `scripts/clippy-elsewhere.py` for Windows and macOS,
  `cargo check --all-targets --target x86_64-pc-windows-msvc` (with the stand-in for the C compiler that `clippy-elsewhere.py` uses, because this container has no MSVC), the 1,206 tests of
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
| ShellCheck 0.12.0                                    | shell, and since #1056 scripts in Dockerfiles, makefiles, pipelines, `package.json` and other files                                                             | `lint`, `lint --fix` | a port of about 400 checks from Haskell                                                         |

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

Java and Kotlin need no download any more for `fmt`, and for `lint` only in the two cases above. For `fmt` in any language the only
program left is an installed RuboCop, for a Ruby setup that needs more than rasp has. In the survey, which ran before #1056, rasp fetched lychee, ShellCheck, shfmt, clang-tidy and mago for other files of the projects, and no jar.

## The other batches, merged in a scratch worktree

Each was merged into this branch alone, with git's own merge. Files not named merge without help.

| Branch         | Commit    | Holds main 264a1e07d | Files that conflict here | with land-63 d4f6b4dd1 alone | Only here        |
| -------------- | --------- | -------------------- | ------------------------ | ---------------------------- | ---------------- |
| wip-joined     | 410d862cb | yes                  | 11                       | 22                           | `WORK-REPORT.md` |
| train-76       | ff023357a | yes                  | 33                       | 37                           | `WORK-REPORT.md` |
| wip-land-73    | aa6e51598 | yes                  | 13                       | 12                           | `WORK-REPORT.md` |
| wip-land-65    | 9915a71e2 | yes                  | 53                       | 53                           | none             |
| stack-71       | fda3783c7 | yes                  | 61                       | 61                           | none             |
| land-71        | 4b4961e7f | no                   | 26                       | 25                           | `WORK-REPORT.md` |
| wip-land-74    | 8f91e750d | no                   | 26                       | 25                           | `WORK-REPORT.md` |
| java-last-line | 9d43e62d7 | no                   | 26                       | 29                           | `WORK-REPORT.md` |

**This batch adds no conflict of its own.** The last column holds `WORK-REPORT.md` at most, which belongs to no merge: every other file conflicts between land-63 and the other batch already. Whoever has solved them for land-63 can add Java
and Kotlin without another decision, apart from the notes about `src/tools/project_formatter.rs` and the new files that read, below at 65.

`wip-joined` is the union that another session builds. **It holds this branch up to b9c80f748, the merge with main included.** What is new here since then is the merge with land-63 d4f6b4dd1, which that union had to solve as well: in its files
its own side can stay, as long as the variables of the Java and Kotlin formatters are still named (see the faults above). `train-76` holds this branch up to 1b0196d0e in the same way. 66 to 70 and 75 are in main; their branches are gone.

`wip-review-72-fixes` holds repairs from a review of this batch, on top of 1b0196d0e. They are not in here, because that review was still going on; `wip-joined` has them. No commit of this branch was rewritten, so all of these merge with it.

The notes below name what to do file by file. They were written with the commits they name; the counts above are of the newest ones.

**land-71 (4b4961e7f)**, 23 files. Its content was put on newer states since, in `reviewed-71`:

- `src/tools/java.rs`, `src/tools/kotlin.rs`, `tests/fmt_java_batches.rs`: 71 repairs how paths are passed to google-java-format and ktlint on
  the JVM. That code is gone here; take this side and drop the test file, whose tests ask for a jar. The fault it covers was tried on this branch:
  a broken `b:3.java`, a broken file with a line break in its name and a broken `k:2.kt` are each named, and the files beside them are formatted.
- `src/tools/mod.rs`: `format_each` of 71 with its `Crashed`; `format_groups` goes, nothing calls it. In `lint` ask
  `if fix || options.diff`.
- `src/cli.rs`: `start_threads` first, then `oxlint::invocation`; the run of oxlint is
  `let code = crash::once("oxlint", || Ok(setup.settle(oxlint::run(script)?)))?;` followed by the question of 71 about `--diff`. `src/cli/again.rs`: `oxlint::invocation(&script_args(..))`.
- `src/fmt/discover.rs`: `merge_biome(&mut merged, read_biome(&parent_path, read, notes)?)` with the `else` of this side, and `merge_biome` for the value too.
- `src/fmt/mod.rs`: `resolve_file` with the closing bracket of this side.
- `tests/fmt_cache.rs`: both blocks. `rasp.toml`, `fmt.ts`, `lint.ts`, `languages.astro`: long lines, both additions.

**wip-land-65 (1e21d82e7)**, the largest: it changes how every file is read. 51 files.

- The rule for all of `src/tools/{checkstyle_compat,checkstyle_config,docker,java,java_inputs,project_formatter,php,rubocop,rustfmt,rust_scope,sql*}.rs`, `src/jvm_package.rs`, `src/loc/mod.rs`:
  keep the code of this side and replace its reads by `rasp_write::own_text`, `own_utf8`, `own_folder`, `is_there` and `list` of 65. New files of this batch, `src/tools/spotless_ktlint.rs` and `src/tools/plugin_pom.rs`,
  read with `read_to_string` and `read_dir` and need the same. The local Maven repository is outside the project, so `published_parent` must keep a plain read.
- `src/tools/project_formatter.rs`: `Build` gets `unread: Option<PathBuf>` of 65 beside the lanes, `read_scripts` fills it when a script exists and cannot be read, and `java_steps`, `kotlin_by_ktlint` ask it when a lane has no
  formatter. `BUILDS` moves out of `build_of` with the value `Arc<Build>`, for `forget_builds`.
- `src/fmt/external_cache.rs`, `src/fmt/mod.rs`: `Known` of 65 carries the content, `Group::found` wraps the lookups; the settings of a Dart file (`settings_of`) and `still_hold` of this side stay as conditions before `keep`. Java and Kotlin are built in
  here and shfmt on main, so `takes_longer_than_its_key` names nothing any more and goes.
- `crates/rasp-write/src/workers.rs`: `threads_that_fit` of 65 chooses the number, `stack::start` of this side the size.
- `src/main.rs`: `reserve_no_space` first, then `crash::watch()`. `src/tools/lint_cache.rs`: `inputs.quiet.later()` in the loop of this side.
- `Cargo.toml` files: `rasp-crash` and `rasp-write` both; build `Cargo.lock` again with `cargo metadata`. `tests/few_open_files.rs`, `tests/daemon.rs`: both.
- Smaller places: `crates/rasp-ruff/src/recall.rs`, `src/cache.rs`, `src/skipped.rs`: the functions of 65, and `warn` of this side stays. `crates/rasp-write/src/lib.rs`: the exports of both.
  `src/doctor/engines.rs`: this side reads the failures that ruff prints, keep it. `src/lsp/worker.rs`: the read of 65, with `is_external(job)` of this side.
  `src/oxlint.rs`: `may_restart(false)`, then `can_start`; `too_deep` and the two functions of 65. `src/tools/cfamily.rs`: 65 stores all results at the end; it has to go through
  `store_unchanged` there, or a file that changed meanwhile is stored with the wrong findings. `src/tools/threads.rs`: the count of 65. `src/tools/tool_key.rs`: both lists in `use`.

**wip-land-73 (efa837e82)**, 11 files, not on the list of the task, but on its way:

- `src/tools/kotlin.rs`, `tests/ktlint_internal_error.rs`: they explain a failure inside the ktlint jar and look for Java. This side; no jar runs here any more. If `rasp doctor` or another part of 73
  asks `java_version`, move it to a file of its own.
- `src/tools/rust/trouble.rs`: `reason_of_a_crash` of this side, with the sections of 73 inside it. `src/tools/rubocop.rs`: huge files alone from 73, with `patience` of this side.
- `src/child.rs`: `stop_if_rasp_ends` and the note about heavy tools. `src/fmt/mod.rs`: `engine::name_skip` with the question of 73 about missing formatters.
- `src/fmt/server_tags.rs`, `src/fmt/template.rs`: both sides change how tags in scripts are found; the expression of 73 also covers comments. Run the tests of both after the merge.
- `src/oxlint.rs`, `crates/rasp-oxc-linter`: as with 69.

**wip-land-74 (8f91e750d)**, 19 files:

- `.github/actions/parity-tools/action.yml`: 74 moves the steps into `scripts/install-parity-tools.sh`. That script has to install what the action of this side does:
  ktlint, google-java-format 2.0.0, Checkstyle 14.5.0 and PMD 7.30.0, which the tests of the built-in formatters compare with, and the older RuboCop.
- `src/tools/java.rs`: 74 still holds the table of google-java-format 2.0.0 that rasp downloads. It goes, nothing starts it any more. `.github/workflows/ci.yml`: the two builds in separate folders of 74.
- `src/fmt/mod.rs`, `src/fmt/discover.rs`: both sides ask the disk less often. Take `Weighed` and `listed` of 74; `blocks` of this side stays in the key, and `BIOME_FILES` stays visible to the crate.
- `src/fmt/depth.rs`: 74 rewrites the walk; run `src/fmt/depth/tests.rs` of both sides. `tests/fuzz_fmt.rs`: the cases of both, Java among them.
- `src/tools/php.rs`: the longer run of 74 inside `fix_or_split`. `src/doctor/engines.rs`: `by_target` and the folder for each run of 74, with `Linted.failed` and `crash::folder` of this side.
- `src/deadcode/glob.rs`: the tests of both. `src/deadcode/js/named.rs`: main calls its module of that name `named`, land-63 calls it `held_back`; changes of 74 to the one of main go there. `src/tools/kotlin.rs`: this side. `src/i18n/*.rs`: both lists in `use`, `Syntax` of 74 in the calls.
