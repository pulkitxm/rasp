# JOI: all waiting batches on top of each other

## Finish line

| Stack | Holds | State |
| --- | --- | --- |
| `stack-69` 6d9502287, `stack-68` 9266c924f, `stack-70` 4678f0d3a | what `main` held after #1034, #1046 and #1051 | landed |
| `stack-65` 398a8b966 | `main` 264a1e07d, land-65 up to f169ab5ef, review of 75 | good. 3728 of 3728 tests of the area (one third of all tests, 3314 of 3314, on the content before the last commits of 65). After the last commits: 727 of 727 tests about audit, cache, unread files and pipelines |
| `stack-71` fda3783c7 (#1068) | 65, land-71, reviews of 65 and 71 | good. Whole workspace on the content before the last commits of 65: all pass after one repair. 3790 of 3790 tests of the area on this content |
| `stack-72` 5920c5a5f | 71, land-72 up to 2572701a9, land-63 | good, but no run of the whole workspace: 3942 of 3942 tests of the area |
| `stack-73` 507cee359 | 72, land-73 up to 9b3c1d806 | good, but no run of the whole workspace: 3948 of 3948 tests of the area |
| `stack-74` 6dbf4e0f0 | 73, land-74, reviews of 72 to 74, `reviewed-75`, `train-76` up to ff023357a | good. Whole workspace on exactly this content: 11,166 of 11,166, and every other test run of CI |

"Tests of the area" are all unit tests of `rasp`, all tests of `rasp-write`, `rasp-shell` and `rasp-infra`, and the test files about the cache, pipelines, dead code, unread files, hooks, threads, Protocol Buffers, audit, env, schema, open files, links, counts of fixes, CI, Terraform, SQL and shell.

All of them are pushed, merge into `main` 264a1e07d without a conflict and then have exactly the tested tree. On each level: `cargo fmt --all --check`, both clippy commands of CI, `scripts/clippy-elsewhere.py` (Windows and macOS), `typos`, `rasp fmt --check` and `rasp --deny-warnings` on the project itself, and the count against the level below, with nothing above 3%. On `stack-74` also: doc tests, `cargo nextest run --locked --no-default-features --bin rasp` (1287 of 1287), the runs for Markdown, CSS and the older RuboCop, and `rasp schema`, which prints exactly `schema/rasp.schema.json`. The step "Hard inputs take instructions in proportion to their size" passes with the release build of `stack-74` (5 of 5). The tests that take a permission away ran again as a user that is not root, with one failure that this container causes (see "Every test that ever failed").

**The batches still move. These commits came after the levels were frozen at about 11:20 UTC and are in no stack:**

| Branch | Commits |
| --- | --- |
| `wip-land-65` | 9915a71e2 "Read every name of a file before one of them is fixed" (code, with tests), 176f1406e (its report) |
| `wip-land-72` | f70b4f747, which brings land-63 up to d4f6b4dd1 (code, with tests; conflicts in `src/tools/shell/embedded.rs`, `src/tools/terraform.rs` and `tests/crash_proof.rs`) |
| `wip-land-73` | 2c8d62a58, 2192c0f46, aa6e51598 (how `tests/growth.rs` measures) |
| `wip-land-74` | dbd95126e, 8f91e750d (05:58): its own merge of `main` and a report. The finished join of 74 is in the stack by way of `train-74` and `reviewed-75` |

The most useful next step: merge them level by level, from 65 up. d4f6b4dd1 is worth it first: crash recovery for unused values of Terraform and for the comparison of Protocol Buffers, with three tests that no level has. 9915a71e2 is about files with two names, which `train-76` counts in another way (see "Tests that were changed").

`git merge -s ours` is the wrong tool for a batch that has merged `main` itself. It lost three pieces here before a comparison of the trees showed it. A real merge brings the conflicts, and most of them are two spellings of one repair.

`joined` is `stack-74` and this report.

`stack-69` is in main (6d9502287, #1034) with the same tree. `train-68` (0b0a212e4) is the first `stack-68` of this work, file by file, and 34 files with further repairs (a faster `rasp deadcode`, more commands in the speed check, PHP versions). So `stack-68` is `train-68`, and it is in main (9266c924f, #1046) with the same tree. The stacks above were joined with it again.

`origin/train-69` came while this work ran. It is the same tree, byte for byte, as my own merge of `train-67-2` (02b0571da) and `land-69`, so `stack-69` is `train-69`.

### How to land and renew a stack

Each stack holds the one below it as a parent, and the batch as another. When stack N is merged into `main` by squash, `main` has the tree of stack N. The stack above then only needs a merge that keeps its own content:

`git checkout stack-<next> && git merge -s ours origin/main`

That is right only when `git diff origin/main stack-<N>` is empty. When it is not, merge the difference: `git merge-tree --write-tree --merge-base=stack-<N> stack-<next> origin/main`.
No WORK-REPORT.md is in a stack. `REPORT.md` is the one of main in every stack.

## Conflicts, and how both sides stay in force

### stack-68 on 69

| File | Solution |
| --- | --- |
| `src/fmt/mod.rs`, `src/tools/golang.rs`, `DIVERGENCES.md`, `tests/hostile_project.rs` | already in train-69: `ignore_files` with the settings of Astro, `variables::path("RASP_GO")` with the Go of the project, both lists |
| `site/src/data/guides/check.ts` | the sentence of the train, which says more |
| `src/config.rs` | the glob check of the train, `files` of a custom rule read with it |
| `src/tools/php.rs` | the count of problems of the train with the edits by rule of 68 |
| `tests/fmt_php.rs` | the tests of both |
| `src/loc/mod.rs`, `tests/loc_parity.rs`, `site/src/data/guides/loc.ts` | an unknown name in `rasp loc --types`: 68 refuses it, the train decided later (24f271c5f) to leave it out with a warning and to print what tokei prints. The later decision holds; `filters_match_tokei` compares with tokei again and checks that the name is told |

### stack-65 on 68

| File | Solution |
| --- | --- |
| `REPORT.md` | land-65 wrote its work report over the public benchmark report. The one of main is back. |
| `crates/rasp-oxc-linter/src/service/runtime.rs` | the check for space stands in the branch that reads from disk |
| `crates/rasp-write/src/workers.rs` | 65 chooses how many threads fit, 68 how large a stack is |
| `src/agents/mcp_server.rs` | the list of 68, and the answer of 65 when no thread can start |
| `src/deadcode/js/*` | the walk of 65 with the files and tsconfigs of 68 |
| `src/tools/php.rs` | one search for each folder (68) that names a file it cannot read (65) |
| `src/tools/{rubocop,tool_key}.rs`, `src/workspaces/*`, `tests/watch/main.rs` | both |
| `src/pipeline/{cache,mod,exec,step,scene}.rs` | a task is cached only when 65's watch over its inputs held and the inputs that 68 found are all known |
| `src/watch/mod.rs`, `tests/watch/main.rs` | the first look of the train, and a line that is shown again when the counts changed (65) |
| `src/tools/php.rs` | the oldest PHP of a folder decides for each rule (train-68). When a `composer.json` cannot be read (65), only the rules that every PHP reads are applied |
| `src/pipeline/mod.rs` | when a file around a step cannot be read, the step runs without its cache (65), over the longer list of files that 68 found |
| `crates/rasp-ci/tests/dockerfiles.rs` | growth is measured (train), and the limit in seconds uses the time of the thread (65) |

### stack-70 on 65

| File | Solution |
| --- | --- |
| `crates/rasp-write/src/workers.rs` | the number of 65 with the condition of 70 |
| `src/audit/mod.rs`, `src/deadcode/js/mod.rs`, `src/skipped.rs`, `src/tools/{dart,links,rubocop,shell}.rs`, `tests/audit_fix.rs` | both |
| `src/env/mod.rs`, `site/src/data/guides/env.ts` | the rule of the train for names such as `env.sample`, with the warning of 70 |
| `src/env/mod.rs` | the list of warnings of 70, with the names made printable (train-68) |
| `src/pipeline/*` | the settings that a step reads (70) are part of the files around a task (65) |

### stack-71 on 70

| File | Solution |
| --- | --- |
| `src/config.rs`, `crates/rasp-ruby/src/cop.rs`, `src/json/canonical.rs`, `src/tools/shell.rs`, docs | both |
| `src/tools/rust.rs` | an empty answer of cargo is doubted (train) after the lints of the manifests are read and the missing target is named (71) |
| `src/pipeline/cache.rs` | a pipe beside the files of a step is not read (71), every other file is read by the reader of 65 |
| `src/pipeline/around.rs` | one list of files around a task: the kinds of 71, the settings of 70 and the watch of 65. A `lint` step hashes the whole project, unless the folder holds only Python, JSON, Terraform or Protobuf |

### stack-72 on 71

| File | Solution |
| --- | --- |
| `crates/rasp-write/src/{workers,stack}.rs` | `start_that_fit`: 65 chooses the number of threads, 72 the size of the stack |
| `src/engine.rs` | comments that turn a rule off are kept by line (72) and end where 68 says |
| `src/hooks/{lint_staged,migrate,mod}.rs` | 72 reads more configs of lint-staged; the hook keeps calling lint-staged when rasp cannot do all of it (70) |
| `src/fmt/external_cache.rs` | the lookup of 72, which compares the content, with the groups of 65 |
| `src/fmt/{depth,discover,editorconfig,mod}.rs`, `src/agents/*`, `src/child.rs`, `src/cli.rs`, `src/cli/again.rs`, `src/main.rs` | both |
| `src/deadcode/js/{config,mod,parse}.rs` | one list of settings that are not followed, with the texts of 72; a value of the wrong type is an error (65, 70) |
| `src/tools/php.rs`, `src/deadcode/mod.rs`, `crates/rasp-oxc-formatter-markdown/src/math_labels.rs` | the split runs, the two lists of notes and the parser inside rasp (72) with the versions, the printable notes and the open formula of train-68 |
| `src/deadcode/js/named.rs` | both batches added a file of this name. The one of 70 is `named_files.rs` now |
| `src/deadcode/python/deps.rs` | the limit for nesting (72) is asked first, then the reader of notebooks (70) |
| `src/tools/{checkstyle_*,docker,java,java_inputs,php,plugin_pom,project_formatter,rubocop,rust_scope,rustfmt,spotless_ktlint,sql*}.rs` | the code of 72, with the reads of 65, which name a file of the project that cannot be read. A pom of the local Maven repository is outside the project and read without that |
| `src/tools/project_formatter.rs` | a file is left alone when its build script cannot be read and no other script names a formatter (65), for each lane of 72 |
| `src/tools/kotlin.rs`, `src/tools/java.rs` | the Java and Kotlin tools of 72 are compiled in, so the code around the jars is gone. The search for Java by `RASP_JAVA` (train) is in `src/tools/jvm.rs` |
| `src/tools/mod.rs` | the counts of problems (train) are also kept over a crash and a new start (72) |
| `src/tools/lint_cache.rs` | a result is stored when the files that it depends on held (65) and the settings are the ones it was made with (72) |

### stack-73 on 72

| File | Solution |
| --- | --- |
| `src/fmt/server_tags.rs` | the linear search of 72, with the rule of 73 that a conditional comment is no comment; the comparison with the old pattern uses the pattern of 73 |
| `src/fmt/template.rs`, `src/child.rs`, `src/tools/cfamily.rs`, `crates/rasp-oxc-linter/src/*`, `src/oxlint.rs` | both |
| `src/tools/rubocop.rs` | the chunks of 72, with a huge file in a chunk of its own (73) |
| `src/tools/rust.rs`, `src/tools/rust/trouble.rs` | killed compiles are named first (72), else the first sorted message (73) |
| `src/tools/kotlin.rs`, `src/tools/mod.rs` | what 73 changed for the ktlint jar is gone with the jar |
| `src/tools/mod.rs`, `to_diagnostics` | the bounded store of shown lines (73) reads as 65 does and knows the places where a run stopped (72) |

### stack-74 on 73

| File | Solution |
| --- | --- |
| `install.sh`, `site/src/data/guides/doctor.ts`, `tests/config_migrate.rs`, `tests/watch/main.rs`, `src/pipeline/exec.rs` | both |
| `src/doctor/engines.rs` | one ruff run for each Python target (74); a crash is named and the rest goes on (72) |
| `src/migrate/eslint.rs` | both batches wrote `without_comments`; the one of 72 stays |
| `src/tools/php.rs` | `run_mago` of 74 for folders with odd names, inside the split runs of 72, with the edits by rule of 68 |
| `src/tools/rust.rs` | an empty answer is doubted (74) after the errors are sorted (73) |
| `.github/workflows/ci.yml` | the base is fetched first and built beside the change in a second worktree (74); a run by hand compares with `main` |
| `.github/actions/parity-tools/action.yml`, `scripts/install-parity-tools.sh` | the script of 74. The checksum of ktlint and the older RuboCop 1.90.0, which 71 and 72 had put into the old action, moved into the script |
| `Cargo.toml`, `src/i18n/*`, `src/schema/mod.rs`, `tests/{env_files,fuzz_fmt}.rs`, `crates/rasp-ruby/tests/*` | both |
| `src/fmt/depth.rs` | the scanner of 72 for patterns, keywords and a limit, with the chains of binary signs, classes and joining keywords of 74; `json5` is gone, `deep_json` reads those files |
| `src/deadcode/glob.rs`, `src/deadcode/js/{mod,plugins}.rs` | train-68 and 74 made the same things faster. The code of the train stays (a pattern is translated only for a path in its folder, plain names of plugins need no expression), with `Dirs` of 74 for the folders above a workspace. The tests of both hold; `plugins_share_the_expressions_that_enable_them` asks the shared store of the train now |
| `src/spell.rs` | the settings are read once for each folder that holds some (74), each read is tried again while a file is replaced, and a result is kept only when no settings changed in between (65) |
| `src/deadcode/js/mod.rs`, `src/deadcode/js/plugins.rs` | the parallel reading of the workspaces (74) with the projects of vitest, the compilers of Vue and the files of netlify and vercel (70) |
| `src/fmt/discover.rs`, `src/fmt/mod.rs` | 73 and 74 made the same two things faster: the listing of a folder and the sizes of the files. The code of 73 stays, the tests of both hold |
| `src/tools/ruby_follow.rs` | the parallel walk of 74 lists a folder with `rasp_write::list` and names one that cannot be read (72) |
| `src/i18n/usage.rs`, `src/tools/rust.rs` | both: shared paths (74) with the masked text of 70 and the errors that stop a crate (71) |
| `crates/rasp-ruby/src/cop.rs`, `DIVERGENCES.md` | a correction that loses a comment is left out (71), unless the finding is about the comment itself (74) |
| `src/audit/static_audit.rs`, `src/deadcode/python/*`, `src/deadcode/rust.rs`, `src/i18n/discover.rs`, `src/schema/mod.rs`, `src/survey.rs` (never-falsely-clean, inside 74) | the walk of 65, which names what it cannot list, passes over named pipes as 74 does; `is_special` in `src/engine.rs` takes the entries of that walk |
| `src/pipeline/{cache,exec}.rs` | 65 and 74 made the same two repairs (a special file has no content, no thread is an error); the code of 65 stays |
| `src/tools/php.rs` | the split runs of 72; the files that `mago.toml` leaves out are named (74) next to the ones that no run reached (72) |
| `src/tools/{java,kotlin}.rs` | what 74 changed for google-java-format and the ktlint jar is gone with them |

### The order that holds now, and where train-75 stands

`main` moved while this work ran. It holds 69 (#1034), 68 (#1046), 70 (#1051) and `train-75` (#1056, 264a1e07d: shfmt inside rasp, shellcheck for scripts in other files, own rules for Terraform), which is not in the brief but landed before the other batches. Each of the four has the same tree as the branch that was joined here. So the stacks are:

`main` (69, 68, 70, 75) < `stack-65` (with the review of 75) < `stack-71` (with the reviews of 65 and 71) < `stack-72` (with 63) < `stack-73` < `stack-74` (with the reviews of 72, 73 and 74, `reviewed-75` and `train-76`).

Other sessions joined the same batches: `reviewed-71` (#1055: 65, 71), `reviewed-74` (#1057) and `train-74` (#1058, the same files as `reviewed-74`), which add 72, 73 and 74 and were made before train-75 landed, and `reviewed-75` (#1064) and `train-76` (#1067), which hold all. Each of them is merged into my stack at its place. So:

- The tree of `stack-71` is the solution for the conflicts of #1055 with main. The orchestrator opened #1068 for it.
- The tree of `stack-74` is the solution for #1057, #1058, #1064 and #1067. It is `train-76` (ff023357a) with the later commits of 65, 72 and 73, the repairs named below, and a few places without copies.

`review-67-fixes` (36be218fd) is only in `stack-74`, by way of `reviewed-75`. Its report calls it unfinished, so the lower stacks leave it out.

What the reviews and my levels share was solved in the same way in nearly every place. Where they differ, the text of the review was taken.

### Every level on train-75

| Level | File | Solution |
| --- | --- | --- |
| 65 | `_typos.toml` | the list of both |
| 65 | `src/deadcode/js/mod.rs`, `src/tools/shell_sources.rs`, `src/tools/mirror.rs` | the new code of 75 with the reads of 65, which name what cannot be read |
| 65 | `src/fmt/mod.rs`, `src/fmt/external_cache.rs` | `settles` of 65 without the look ahead for shfmt, which is a part of rasp now; the user file of shfmt stays in the key |
| 65 | `src/cli.rs`, `src/tools/infra.rs` | train-70 keeps the line breaks of a warning, the review of 75 escapes them, because the name of a file could start a line with `::error`, a command for GitHub. Warnings of RuboCop have several lines on purpose. So the lines stay, and every note that a tool writes is escaped where it is noted |
| 71 | `src/pipeline/{mod,step}.rs`, `src/cli.rs`, `src/tools/{mod,proto,shell}.rs`, `languages.astro` | both: `compared` of 75 for the breaking rules of Protobuf, inside the list of files of 71 |
| 72 | `crates/rasp-oxc-linter/src/{loader,service/runtime}.rs` | the `source_type` of 72, which knows the kinds that 75 had added in a function of its own |
| 72 | `src/tools/mod.rs`, `src/fmt/{mod,external_cache}.rs`, `src/tools/{missing,java,shell}.rs`, `src/watch/depends.rs` | 72 took the jars out and 75 took shfmt out, so RuboCop is the only formatter that is still a program. What served only the others is gone: the group that began before its key, `src/tools/mirror.rs`, the parts for three formatters in `BATCHED` |
| 72 | `src/tools/terraform.rs`, `src/engine.rs` | the own rules of 75 ask the store of `rasp-ignore` comments of 72 |
| 72 | `src/tools/shell_scripts.rs` | the scripts in other files (75) are checked in the folder that 72 cleans up after a crash |
| 72 | `src/tools/{proto,rubocop}.rs`, `src/audit/static_audit.rs`, `THIRD-PARTY.md`, docs | both |
| 73 | `src/oxlint.rs`, `src/strict.rs`, `src/tools/mod.rs`, `tests/fmt_unchecked.rs` | both; the sentence about `exclude` was printed by 73 and by 75, it is said once now, at the end |
| 74 | `src/deadcode/js/mod.rs` | the workspaces are read in parallel (74), and the files that serve only development are known by `dev_only` (75) |
| 74 | `src/cli.rs`, `src/schema/mod.rs`, `src/strict.rs`, `.github/workflows/{twice,candidate}.yml` | both |

### The last commits of land-65 (up to f169ab5ef)

land-65 had moved on and had merged `main` in its own way. Most of the conflicts are two spellings of the same repair. **Four repairs with their tests were missing in every level until then, also in the `stack-71` of #1068 (c2ec75c95) and in the first `stack-74` (b84f6869c).** Two commits (5dcb64229 and 09b74192f) are about the cache folder that rasp makes itself: it no longer counts as a change by someone else.

| Level | File | Solution |
| --- | --- | --- |
| 65 | `src/pipeline/mod.rs`, `src/tools/proto_breaking.rs` | new from 65: a cached lint step also watches the folder that Protobuf files are compared with (`the_files_that_a_lint_step_compares_with_are_watched`) |
| 65 | `src/deadcode/js/named.rs` | new from 65: nothing is removed while git cannot tell what it tracks. From 72 on the file is `held_back.rs`; from 74 on its search asks `can_walk_at_once` through `files_below_with` |
| 65 | `src/hooks/migrate.rs` | new from 65: every helper stays while one cannot be read |
| 65 | `src/tools/proto_base.rs` | main follows links and passes over those that lead nowhere, 65 walks with the walk of rasp. Both, and a refusal of the system behind a link is an error and not "nothing there" |
| 65 | `crates/rasp-shell/src/editorconfig.rs` | main tells folders and devices apart, 65 waits for a free file: the reader of 65 inside the cases of main |
| 65 | `src/audit/static_audit.rs`, `src/env/mod.rs`, `src/schema/mod.rs`, `src/tools/links.rs`, `src/tools/php.rs`, `src/tools/shell_sources.rs`, `crates/rasp-write/src/workers.rs`, `src/pipeline/cache.rs`, `REPORT.md` | the text of the stack or of main, which does the same |
| 65 | `tests/refused_threads.rs`, `tests/fmt_stable.rs`, `tests/cache_honest/formatters.rs` | the tests of the stack: they use a program that rasp still starts on every level, ktlint is a part of rasp from 72 on |
| 71 | `src/audit/discover.rs`, `src/audit/fix/site.rs` | f169ab5ef of 65 is the repair that the review of 71 already has: a closed folder is not named when the audit leaves it out. The review does that only for the static audit, so a folder that the browser would open is still named. Its version holds from 71 on |
| 71 | `crates/rasp-write/src/own.rs` | `create_folders` of the review of 71, which also takes a relative path |
| 71 | `src/skipped.rs` | `walked_but` of the review of 71 is built on `walked_with` of 65 |
| 71, 74 | `src/pipeline/mod.rs` | the files compared with are watched beside the settings around a step |
| 72 | `src/tools/terraform.rs` | each file is read once (72), and with the reader of 65 that names what it cannot read |

## Faults that only the joined code had

| Stack | Fault | Repair |
| --- | --- | --- |
| 65 | `src/watch/mod.rs`: 69 looks first without words, 65 counts the skipped files; the second look said nothing when only the counts changed | the look stays silent only when the counts are the same as well |
| 70 | two packages with the same name in one workspace were one in `rasp deadcode` (68 reads them apart, 70 keyed them by name) | `held` in `src/deadcode/mod.rs` keeps them apart |
| 71 | `src/tools/rust.rs`: 65 doubts an empty answer of cargo, 71 takes the target folder away; the doubt ran before the folder was known | the order is manifest lints, errors, target folder, then the doubt; the folders come from `build_folders` |
| 72 | a config of lint-staged that a command names in quotes was not found, because 70 and 72 split the command in different ways | `quoted_lint_staged` in `src/hooks/migrate.rs` |
| 72 | a config of biome that cannot be used was named without a reason | `reason_of` in `src/fmt/discover.rs`, test `a_biome_config_that_cannot_be_used_says_why` |
| 72 | the linear reader of `rasp-ignore` comments (72) read names as main did, the train (69) had changed what a name is (`rasp-ignore custom/a)`, `-->`, quotes, a backslash) | the reader in `src/engine.rs` is written new: one pass from the end of a line, with the rules of the train. It was compared with the plain reader of the train on 600,000 random texts, and 80,000 markers on a line take 4 times as long as 20,000 |
| 72 | a file that a fixer saved was counted twice in `filesFixed` (71 counts at the end, 72 at each save) | `save_among` in `src/tools/mod.rs` counts once |
| 72 | with little address space `rasp fmt` ended with "memory allocation failed" and no exit code: 65 asks for 42 MiB before it starts, and the formatters for Java and Kotlin inside rasp (72) need more | `rasp fmt` asks for 64 MiB and names the limit |
| 73 | the plain pattern for browser code (`src/fmt/server_tags/before.rs`), which 72 compares its search with, read past an empty comment after 73 had changed it | the pattern ends at the first `-->` |
| 74 | 100,000 levels of `[{"a":{},"b":` in `tsconfig.json` or `biome.json` took minutes: 72 took out the crate `json5` that had stopped early, and the depth check of 74 was not asked there | every JSON5 text of a project goes through `deep_json` with the limit for its depth |
| 74 | `most_levels` made the search for blocks of scripts more than 4 times slower for 2 times the text in a debug build | a table of the bytes that open or close a level |
| 74 | a script that is nested deeper than 20,000 levels was called "does not parse" by the check of 74, before the check of 72 could stop the analysis | `shallow` in `src/deadcode/js/parse.rs` asks once: the levels of 72 and the long chains of 74 |
| 74 | `rasp i18n` said nothing about a script that it searches as plain text, or only "cannot parse": the check of 74 for depth came before the one of 72 that names the reason | both ways name the file and the limit (`why_too_deep` in `src/i18n/ast.rs`) |
| 74 | `rasp lint` had two limits for depth: 20,000 levels (72, which runs on large stacks) and the lower ones of 74 (1,000 blocks, chains of 12,000), so a script that 72 lints was left out | one limit of 20,000 levels for every kind of nesting (`src/fmt/depth.rs`). 65 kinds of nesting with 19,900 levels were linted without a crash, and `a_repeated_lint_reads_deep_scripts_on_large_stacks` holds again |
| 74 | the parallel walk of 74 for C and Protocol Buffers lost files when the system refuses more open files, which 72 repairs in the plain walk | `every_file` in `src/tools/mod.rs` walks one folder at a time then |
| 74 | the workspaces of `rasp deadcode` are read in parallel (74), and 70 looked for the source of a compiled script in the packages that were read so far | the build folders of all packages are read first |
| 70 | `"ktlint/" = "off"` in `rasp.toml` was an unknown rule: #1034 refuses names without a rule, 70 tests this one, which `rasp lint` prints for a Kotlin file that does not parse | `src/rules.rs` knows that name |
| 71 | `rasp lint --fix` left backquotes around a here-string (`<<<`): the new check of 71 looked for `<<`, #1034 had learned to tell them apart | `src/tools/shell/fixes.rs` tells them apart too |
| 72 | the problems that were fixed before a crash were not counted after the new start, and a run under `RASP_PREVIEW_DIFF` started again with what it had not written | the way of land-72: `fixed_so_far` in `crates/rasp-write/src/tally.rs`, `everything_done` in `src/crash.rs`; `problems_fixed_before_a_crash_are_counted_once`, `a_preview_shows_every_fix_after_a_crash` |
| 74 | `rasp i18n` searched a script with 1,000 levels of brackets as plain text, so a key that is named only in a comment counted as used: the limit of 74 is for reading on a small stack, 72 reads on large ones | `why_too_deep` in `src/i18n/ast.rs` asks for the 20,000 levels of 72 and the chains of 74; `what_a_smaller_stack_could_not_check_is_never_passed_or_cached` |
| 74 | a chain of 20,000 strings in a call was "nested more than 20000 levels deep": the measure of 74 counts the bracket of the call as two levels, and `deeply_nested_code_does_not_end_a_lint_run` (main) wants the chain linted | `rasp lint` allows these two levels on top (`WEIGHT_OF_A_CALL` in `src/fmt/depth.rs`) |
| 65 | 75 calls `proto_breaking::states` with the list of files that 65 had turned into a record, and compares two states without the kind of listing that 65 asks for: neither file had a conflict, and neither compiled | both calls follow 65 |
| 72 | `rasp schema` filled in the files that it could not check twice, once for 65 and once for 72 | one list: what was not read, then what stopped a run |
| 72 | the Java part of the lint cache (`Policy::java`) and `src/tools/mirror.rs` had no user left | removed |
| 65 to 74 | tests that used shfmt as an example of a program that rasp starts: 75 made it a part of rasp | they use RuboCop, with the same promise (`cache_honest`, `fmt_stuck_file`, `child_limits`, `honest_formatters`, `missing_tools`, `lsp`), and `rasp doctor update` for the download in `refused_threads` |
| 72 | `scripts/hostile-run.py`: train-75 tries the missing download with a Java file, which 72 formats itself | from 72 on `rasp fmt` without a network succeeds, and the proxy that does not answer is tried with `rasp lint` |
| 72 | `init_does_not_download_what_is_turned_off` found nothing left to download | it leaves shellcheck on |
| 72 | the slow stand-in for RuboCop in `tests/fmt_stuck_file.rs` printed another program, which `rasp fmt` refuses | it prints the same program in another layout |
| 72, 73 | `_typos.toml` had the list of files twice after the merge | one list |
| 73 | 75 names every PHP file with a NUL byte as not checked, 73 lets Mago check it | the last merge of `land-73` satisfies the tests of both: Mago checks the file, and only when it stops at the NUL byte is the file named as not checked (`stops_at_a_nul` in `src/tools/php.rs`) |
| 74 | the table of `tests/never_falsely_clean.rs` and `a_report_of_pmd_without_files_is_told` took Checkstyle and PMD for programs. Since 72 rasp has their rules itself | both get a config with a rule that only the official program has |
| 74 | the table of `tests/never_falsely_clean.rs` had shfmt as a program | it is a built-in engine there now, with every row about files |
| 71 | 65 and 71 each added a kind of problem, and the list `ALL` in `src/engine.rs` had the length of one of them | 12 kinds |
| 72 | the stand-in for a formatter (`tests/support/fake_formatter.rs`, 72) did not hand its arguments on, so the "file that never ends" of 65 ended | `print "$@"` |
| 72 | `tests/tool_downloads.rs` and two tests about a formatter that cannot start or be installed: 75 had moved them from shfmt to google-java-format, which 72 compiled in | the downloads are tested with the jar of Checkstyle and with shellcheck, which rasp still downloads, and the missing formatter with RuboCop |
| 65 | `later_passes_over_text_on_stdin_are_cached` (main) made its cache folder and its log beside the project during the first run, and 65 stores nothing when a folder above the project changes meanwhile | the test makes both before |
| 72 | clippy asked for docs in the scanner of the YAML parser: 75 made that parser public, 72 hands its scanner on | `pub(crate)` |
| 71 | `the_last_of_fix_and_no_fix_counts` (75) expects exit 1 for `--fix --diff` with a SQL file, 71 ends with 2 because there is no diff of that file | the test asks for 2 and for the name of the file |
| 72 | `tests/shared_format_runs.rs`, `tests/fmt_second_run.rs`, `tests/unprepared_system.rs`: 75 had moved them from shfmt to google-java-format and ktlint, which 72 compiled in | they start RuboCop, the last formatter that rasp starts |
| 74 | the walk of one folder at a time was repaired by land-74 too (`files_below` in `src/survey.rs`) | the way of the review, which stops the parallel walk when the system refuses a folder |
| 72 | `crates/rasp-oxc-formatter/src/formatter/context/mod.rs`: 72 keeps the answers about chains there, 75 the place of a lone `?` | both fields |
| 74 | clippy: `names` beside `named` in `src/deadcode/js/mod.rs`, and `lint` in `src/tools/mod.rs` grew over 120 lines | another name, and `counted` for the number of checked files |
| 71, 72 | clippy: `lint` in `src/tools/mod.rs` and `validate` in `src/schema/mod.rs` grew over 120 lines when both sides added to them | `counted` and `failures`, the second as 74 has it |
| 74 | `src/deadcode/glob.rs`: 72 matches a pattern with one star without an expression, 74 builds each pattern once | both; the test of 72 with random patterns replaces the older one with fixed patterns, `a_pattern_is_built_once` stays |
| 72 | `rasp lint --fix` took unused local values of Terraform out in one round only, when rasp had started again after a crash: 72 does not count a file twice, and the loop of the earlier batch took "no file counted" for "nothing written". Found by the session of `reviewed-75` | `write_fixes` says how many files it wrote. Test: `a_chain_of_locals_goes_when_an_earlier_process_wrote_the_file` |
| 74 | `reviewed-75` (e58765bf7) is a second, independent join of the same batches. After both were done they differed in 85 files, nearly all in wording or in the newest commits of one side | merged into `stack-74`. In 13 of 16 conflicts its text was taken; `src/engine.rs` and `silence` in `src/tools/terraform.rs` keep the way without copies |
| 72, 74 | `site/src/pages/docs/performance.astro` and `configuration.astro` were not in the layout of `rasp fmt` after the merges, so "rasp checks itself" would fail (it did for #1067) | formatted. `rasp fmt --check` runs on every level now |

Faults of one batch alone, repaired in the stack:

- 73 (ff00eedee): the test about large C files divides whole numbers, which `scripts/clippy-elsewhere.py` refuses. The sizes are products now.
- `train-76` (ff023357a): `create_dir` in a test of `src/cache/quiet.rs`, which clippy refuses, and `site/src/pages/docs/configuration.astro` is not in the layout of `rasp fmt`. Both make its CI fail.
- 65: `rasp run` and `rasp plan` needed 9.5% more instructions, because every file was matched twice against the inputs of a task and its name was taken apart piece by piece. land-65 did not see it, since #1046 added these two commands to the speed check only later. `src/pipeline/cache.rs` does both once: 9% fewer instructions than main now, test `the_name_below_a_folder_is_the_one_of_the_standard_library`.
- 65: the program of the test `an_answer_comes_once_its_thread_has_ended` (1482d3f39) never ended. The test makes a mistake on purpose, the thread then waited forever inside the panic hook, and the test program waits for the lock of that hook when it ends. nextest would have stopped it after 20 minutes, on every system. The thread waits only where a panic ends the program (a release build) and ends by itself elsewhere (`src/fmt/mdx.rs`).
- 65: `_typos.toml` did not leave out `tests/cache_honest/spelling.rs`, `tests/unreadable_configs.rs` and `tests/few_open_files.rs`, which hold misspelled words on purpose. The check "Spelling" of CI fails without it.
- 70: the same for `tests/hooks_run_meaning.rs` and `tests/other_encoding.rs`.
- 72: the same for `tests/jvm_odd_build_files.rs`.
- 74: the same for `tests/i18n_written_files.rs`.
- 75: `rasp lint` took a compiled program without an extension for a script when it held the words `terraform` and `console`, read every such file up to 4 MB, and kept a local value that is not used. The tests about cuts failed in a folder that holds the built tests. A file with a NUL byte in its first block is left out now (`crates/rasp-infra/src/tflint/own/project.rs`, `tests/terraform_unused_locals.rs`).

## Tests that were changed, and why

- `src/env/mod.rs`, `an_example_that_is_not_there_is_an_error` (70): it used `env.sample` as a name that is no example. The train documents that it is one. The test uses `env.txt` now.
- `tests/hooks.rs`, table `LINT_STAGED` and `migrate_keeps_simple_git_hooks_with_a_part_it_did_not_import` (72): 72 dropped the call of lint-staged and named what was lost, 70 keeps the call when rasp cannot do all of it. The safe rule of 70 holds, so the expected hooks are the ones that still call lint-staged.
- `tests/fmt_java_batches.rs` (71, main): both tests asked for a program or jar of google-java-format, which 72 compiled in. They test the same promises with the formatter of rasp now.
- `tests/kotlin_parity.rs`, `a_file_that_overflows_the_stack_of_ktlint_costs_only_its_own_result` (71): the same, with a file that is nested deep enough for the linter of rasp.
- `formatting_stops_with_an_error_when_large_stacks_cannot_be_allocated` (main) was replaced by 72 with `fewer_threads_run_when_the_address_space_cannot_hold_all_of_them`.
- `every_run_gets_large_and_small_files` (73) is gone: it tested `dealt` in `src/tools/mod.rs`, which only shared files out over runs of the jars.
- `src/engine/before.rs` (72): the plain reader that the new one is compared with is the one of the train (69) now, with six more pieces of text (brackets, a quote, a backslash, `%}`, `-`).
- `every_marker_on_a_line_names_the_rules_after_it` (72): `rasp-ignore (one)` and `rasp-ignore (rasp-ignore-old )` silence nothing. The code of the train (69) decides this on purpose: a word in brackets is neither a name nor an empty list. 72 had written down the old answer.
- `findings_under_settings_that_were_there_for_a_moment_are_not_kept` (65): the helper gives the run the inputs that a real run has since 72.
- `a_component_never_gets_an_export_in_its_markup` (70): an Astro page keeps its unused export. 68 takes every export of Astro, Svelte and MDX as used, because the framework reads some of them by name (820dfcf4a). The case of Vue still removes the word.
- `an_mcp_check_of_changed_files_in_a_folder_writes_nothing` (72): `fix` is refused by the tool since the train. The test checks the refusal and then the call without it.
- `every_other_command_names_the_threads_it_could_not_start` (65): `rasp deadcode` and `rasp i18n check` run on the threads with a large stack since 72, which `RUST_MIN_STACK` does not touch. They give the full answer now, so they moved into `these_commands_answer_the_same_without_other_threads`. With a real limit (`ulimit -u 1` as a user that is not root) they still end with 2 and name the threads. `rasp doctor` names both linters.
- `the_linter_for_editors_names_the_threads_it_could_not_start` (65): the same exit code with the words of the check that comes first.
- `a_file_with_a_line_break_in_its_name_is_named_and_blames_no_other` (71): the train shows a hidden character of a name as `\x0A`, so the test looks for that.
- `an_old_listing_is_used_when_no_thread_can_look_for_files` (72): the walk on one thread (65) also finds the files without a listing, so both answers are compared.
- `filters_match_tokei` (68): see the table of stack-68.
- `lint_reports_scripts_that_are_nested_too_deep_and_lints_the_rest` (main): the exit code is 2 where it was 1. 74 says for the same kind of file, in `a_deep_script_does_not_end_the_check_of_the_others`, that a file which was not checked makes the run incomplete. The stricter answer holds, and the messages are the same.
- `tests/nested_files.rs` (74): a script that is too deep is named with the limit of 20,000 levels, and the command ends with 2.
- `tests/fmt_nesting.rs` and the unit tests of `src/fmt/depth.rs` (74): the same limit.
- `an_error_inside_a_ktlint_rule_is_told_without_its_stack_trace` and `java_never_leaves_out_why_a_rule_failed` (73) are gone: they tested the output of the ktlint jar, which 72 replaced with a linter inside rasp.
- `a_fix_of_ktlint_counts_what_it_corrected` (main): the version of land-72, for the same reason.
- `java_is_formatted_below_a_folder_that_is_not_text` (74): it gave the program of google-java-format, which 72 compiled in. The same promise is tested with the formatter of rasp.
- `tests/support/falsely_clean` (74): ktlint and google-java-format are parts of rasp since 72, so the table counts them as built-in engines, with every row about files, and the stand-ins for their programs are gone. So are `google_java_format_that_prints_something_is_told` and `ktlint_that_fails_with_an_empty_report_is_told`, which tested the output of these programs.
- `a_pattern_is_built_once` (74): asks the shared store of the train.
- `tests/ruby_project_folder.rs` and `an_empty_comment_in_a_chain_is_kept` (72): the versions of daeb912dd, in which land-72 follows #1034.
- `tests/crash_proof.rs` (72): four tests send signals, and the rule of 70 in `tests/signals_heard.rs` wants `signals::are_heard()` in such a program.
- `a_folder_is_asked_only_for_the_names_it_holds` (73) and `settings_files_are_found_in_their_order_in_a_small_and_a_large_folder` (74) test the same function now; both stay.

- `a_file_with_two_names_counts_for_both` (main) is `a_file_with_two_names_has_the_same_count_in_every_run` in `stack-74`: the last commit of `train-76` (ff023357a) counts the problems of a file with two names once, because the number was 1 or 2 by chance, and did not change this test, so it fails there too. **Open:** Python and JavaScript count once now, Swift still counts both names. That is for the session of `train-76` to settle.

## Test names

The names of all tests of `main`, of each batch and of each review were compared with the stack. `stack-74` holds 13078. No name is missing by accident:

- 36 names of `main` are gone because land-72 removed them itself (the tests of the jars of ktlint, google-java-format, Checkstyle and PMD, which rasp no longer starts).
- `a_file_with_two_names_is_one_file_and_its_problems_count_for_each_name` is `a_file_with_two_names_is_one_file_and_its_problems_count_once` in `train-76`.
- `a_batch_that_fails_is_split_until_the_file_is_found`, `a_shfmt_that_stops_on_the_second_try_is_a_failure`: removed by train-75, which made shfmt a part of rasp. So is `a_batched_java_format_past_the_time_limit_fails_its_files`, and `shell_and_java_formatter_settings_reach_shfmt_and_google_java_format` is `shell_and_java_formatter_settings_reach_their_formatters` in `main`. `land-74` still has the old names.
- `a_named_python_file_stays_as_it_is_when_no_thread_can_look_for_it`: 65 has `a_named_python_file_is_formatted_when_no_thread_can_look_for_it` instead.
- `a_tool_that_must_be_downloaded_is_named_when_no_thread_can_look_for_its_host` is `a_download_is_named_when_no_thread_can_look_for_its_host`, with `rasp doctor update`.
- `fmt_names_the_formatter_that_could_not_be_installed` is `fmt_names_the_formatter_that_is_not_installed`, with RuboCop.
- `common_dir_is_the_shared_parent`, `mirror_keeps_each_file_under_one_shared_directory`, `two_sources_never_share_a_mirrored_file`: they tested `src/tools/mirror.rs`, which copied files for jars and shfmt. After 72 and 75 together nothing used it, so it is removed.
- `a_star_at_the_end_matches_like_its_expression` (review of 72) is replaced by `one_star_matches_like_its_expression` of land-72, which tries 3000 random patterns.

## Numbers

Instructions, `scripts/bench.py count` with `GITHUB_ACTIONS=true --limit 3`. Every count ended with exit 0.

| Command | `main` 264a1e07d | 65 on main | 71 on 65 | 72 on 71 | 73 on 72 | 74 on 73 | `stack-74` | 74 against main |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| start | 2,133,247 | -0.0% | +0.0% | +0.7% | +0.1% | -0.4% | 2,143,200 | +0.5% |
| check cold | 41,955,337 | +0.1% | +0.0% | -1.2% | +0.1% | +0.0% | 41,948,012 | -0.0% |
| check warm | 22,423,239 | +0.0% | -0.0% | +0.6% | -0.0% | -0.0% | 22,967,176 | +2.4% |
| fmt cold | 365,053,478 | +0.4% | +0.1% | -1.5% | +0.1% | +0.0% | 362,230,921 | -0.8% |
| fmt warm | 34,656,409 | +1.8% | +1.0% | -13.1% | +1.1% | -0.7% | 31,303,037 | -9.7% |
| fmt rust | 33,508,531 | +0.6% | +1.5% | +0.3% | +0.0% | -0.1% | 34,258,495 | +2.2% |
| lint cold | 179,286,781 | +1.0% | +0.0% | -1.2% | +0.1% | +0.1% | 179,656,359 | +0.2% |
| lint warm | 60,364,352 | +0.4% | +0.0% | -0.0% | -1.0% | +0.2% | 60,820,388 | +0.8% |
| spell cold | 309,350,347 | +0.0% | -0.0% | +0.1% | -0.0% | +0.5% | 311,207,668 | +0.6% |
| spell warm | 209,039,851 | +0.0% | -0.0% | +0.1% | +0.0% | +0.7% | 210,704,288 | +0.8% |
| grep | 12,130,077 | +0.0% | -0.0% | +0.1% | +0.0% | -0.1% | 12,146,636 | +0.1% |
| files | 14,448,025 | -0.1% | +0.0% | +0.1% | -0.1% | -0.1% | 14,460,026 | +0.1% |
| loc | 22,243,648 | +0.7% | -0.0% | +0.7% | +0.0% | +1.5% | 22,864,492 | +2.8% |
| lint | 158,697,833 | -0.6% | +0.3% | +0.1% | -0.0% | +0.3% | 159,323,648 | +0.4% |
| lint one | 4,370,157 | +0.2% | +0.1% | +1.5% | +0.1% | -0.1% | 4,447,269 | +1.8% |
| long line | 185,515,251 | +0.0% | +0.0% | -0.2% | -0.0% | +0.1% | 185,181,625 | -0.2% |
| python lint cold | 599,113,948 | +0.2% | -0.0% | -2.9% | +0.0% | +0.2% | 584,500,208 | -2.4% |
| python lint warm | 41,653,522 | +0.0% | +0.0% | +0.2% | +0.0% | -0.0% | 41,755,808 | +0.2% |
| python fmt cold | 708,884,576 | +0.1% | -0.0% | -1.1% | +0.0% | +0.1% | 704,117,494 | -0.7% |
| python fmt warm | 15,844,086 | +0.1% | +0.0% | -0.5% | +0.9% | -0.1% | 15,918,884 | +0.5% |
| deadcode js | 110,617,815 | -0.6% | -0.0% | -0.1% | +0.0% | -9.4% | 99,564,781 | -10.0% |
| deadcode python | 112,209,990 | -0.8% | -0.0% | -0.1% | -0.0% | -77.3% | 25,199,781 | -77.5% |
| audit web | 15,979,571 | +0.1% | +0.0% | +0.1% | +0.0% | -0.0% | 16,019,860 | +0.3% |
| i18n check | 92,652,831 | -1.0% | -0.0% | -0.1% | -0.0% | -1.0% | 90,793,223 | -2.0% |
| schema check | 31,327,653 | -3.2% | +0.1% | +0.1% | +0.0% | -9.3% | 27,557,107 | -12.0% |
| run warm | 45,863,600 | -10.1% | +0.0% | +0.1% | +0.0% | -0.0% | 41,243,192 | -10.1% |
| plan | 45,754,692 | -10.2% | +0.1% | +0.1% | +0.0% | +0.0% | 41,122,546 | -10.1% |
| ci import | 58,350,384 | +0.2% | +0.0% | +0.1% | -0.0% | -0.0% | 58,532,262 | +0.3% |
| doctor | 49,919,667 | -0.1% | +0.0% | +0.5% | -0.0% | +0.4% | 50,331,396 | +0.8% |
| watch | 368,185,555 | +0.8% | +0.3% | +1.0% | +0.1% | -25.3% | 280,458,704 | -23.8% |
| binary bytes | 166,347,928 | +0.3% | +1.1% | +6.0% | +0.0% | +1.0% | 180,589,880 | +8.6% |

Where one level needs more than 1% more, the same commands were measured by function with callgrind on the project of `bench.py`, one run for each level:

- `fmt warm`: 65 +1.8% and 71 +1.0% in the count, +0.1% and +0.5% by function. So most of it is variation between two runs, and the rest on 71 is that each file asks for its settings in a way that notices a folder that cannot be listed. 73 +1.1% in the count is +0.6% by function. 72 needs 13.1% less.
- `loc` on 74: +1.5% in the count, +2.2% by function, and on 73, where the count sees nothing, +1.9%. The extra work is in the comparison of paths and in the search for work among threads: the order in which the files are found changes, and with it the work of sorting. On 74 there is also memory that is cleared for one more structure (50,000 instructions, the same for every project). No loop over the files got longer.
- `lint one` on 72: +1.5% in the count, 2.2% less by function. It is a run of 4.6 million instructions, and waking threads makes up the difference.
- `fmt rust` on 71 (+1.5%): not measured by function, so its cause is open.
- The program is 6.0% larger with 72 (Checkstyle, PMD, ktlint and google-java-format are parts of rasp).

Against `main`, `stack-74` stays below 3% everywhere (`loc` +2.8% is the most) and needs much less for `rasp deadcode`, `rasp schema`, `rasp run` and `watch`.

## Every test that ever failed

"Joined" means that the test failed because two sides met; the repair is in one of the tables above. The names after the colon are the stacks.

| Test | Stack | Why, and what was done |
| --- | --- | --- |
| `loc_parity` (6 tests), `swift_parity::fmt_matches_swift_format`, `…_on_every_example` | 69 | tokei and swift-format 6.4.4 were not installed in this container yet. Both are, and the tests pass |
| `loc_parity::filters_match_tokei` | 68 | joined, see the table of stack-68 |
| `ruby_fix_keeps_programs::a_new_cop_keeps_the_text_of_a_heredoc`, `ruby_fmt_syntax::layout_never_changes_what_a_ruby_program_reads`, `ruby_missing_plugin::an_option_that_changes_what_rubocop_does_…` | 68 | only in the step of CI with the older RuboCop, which writes heredocs in another way and does not know `--diff`; with the version of CI they passed. land-68 repaired the three tests before it landed |
| `refused_threads::every_other_command_names_the_threads_it_could_not_start`, `the_linter_for_editors_…` | 65, 74 | joined, see "Tests that were changed" |
| `cache_honest::formatters::a_config_that_was_there_only_during_the_run_is_forgotten` | 65 | the stand-in for the formatter; repaired in the test |
| `fmt_stable::later_passes_over_text_on_stdin_are_cached` | 65 | joined |
| `lint_fix_switches::the_last_of_fix_and_no_fix_counts` | 71 | joined |
| `shell_parity::lint_fix_leaves_a_here_document_between_backticks` | 71 | joined |
| `cfamily_lint_parity::a_file_with_a_line_break_in_its_name_…` | 71 | joined, see "Tests that were changed" |
| `fmt_stuck_file::a_file_that_the_formatter_never_finishes_fails_alone` | 72 | joined, two faults one after the other: the stand-in printed another program, and it did not hand its arguments on |
| `tool_downloads` (8 tests), `tool_failures::fmt_names_the_formatter_that_could_not_be_installed`, `unprepared_system` (2 tests), `missing_tools::init_does_not_download_what_is_turned_off` | 72 | joined: they used a program that is a part of rasp now |
| `crash_proof` (2 tests), `memory_limits::what_a_smaller_stack_…`, `refused_threads::a_limit_on_memory_…`, `lint_threads::a_repeated_lint_reads_deep_scripts_on_large_stacks` | 72 | joined |
| `bin/rasp engine::before::ignore_comments_…`, `engine::tests::every_marker_on_a_line_…`, `tools::lint_cache::tests::findings_under_settings_…` | 72 | joined |
| `hooks::lint_staged_without_a_config_keeps_running`, `hooks::migrate_reads_or_names_every_lint_staged_config` | 72 | joined |
| `fmt_java_batches::many_files_are_split_…`, `ruby_project_folder::the_options_file_of_a_project_…`, `signals_heard::every_test_program_that_sends_a_signal_…`, `rasp-rustfmt formatting::an_empty_comment_in_a_chain_may_go` | 72 | joined, see "Tests that were changed" |
| `bin/rasp fmt::server_tags::before::browser_code_…` | 73 | joined |
| `honest_lint::a_file_with_a_nul_byte_…`, `honest_lint::php_with_other_bytes_keeps_its_findings` | 73 | joined: 75 and 73 want opposite things for PHP with a NUL byte |
| `ktlint_internal_error` (2 tests) | 73 | removed, see "Tests that were changed" |
| `unparsed_rules::a_file_that_a_linter_cannot_parse_…` | 70 | joined |
| `bin/rasp deadcode::js::blocks::tests::marks_that_never_close_take_little_work`, `deadcode_nesting` (2 tests), `deep_files::translations_are_checked_next_to_deep_scripts`, `fmt_nesting` (2 tests), `hard_inputs::nesting::nested_code_is_linted_on_a_small_main_stack`, `lint_nested_code::deeply_nested_code_…`, `nested_files::deep_settings_are_named_…` | 74 | joined: the limits for depth of 72 and 74 |
| `deadcode_read_in_full::a_component_never_gets_an_export_in_its_markup`, `odd_folders::java_is_formatted_below_…` | 74 | joined, see "Tests that were changed" |
| `never_falsely_clean::no_cell_of_the_table_is_falsely_clean`, `faults::a_report_of_pmd_without_files_is_told` | 74 | joined: Checkstyle, PMD and shfmt are parts of rasp |
| `bin/rasp tools::swift::tests::a_fix_does_not_write_over_an_edit_made_while_rasp_ran` | 74 | joined: the one file that was saved counted as two (2, 0 and not 1, 0) |
| `rasp-infra terraform_own::an_unused_local_can_be_cut_out_with_its_lines`, `a_local_in_a_linked_file_or_folder_stays` | 75 | a compiled program was taken for a script |
| `rasp-write linked::unix::a_disk_with_little_room_leaves_the_old_or_the_new_text` | 71 | only as a user that is not root: the test mounts a small disk, and that user has no `sudo` here. As root it passed in the whole run |
| `hostile_project::the_notes_of_a_command_send_nothing_to_the_terminal` | 74 | joined: the newest `land-72` says "rasp cannot express" where the review of 74 looks for "is not a command". The promise held, no control character reached the terminal. The test looks for the new words |
| `lint_fix_counts::a_file_with_two_names_counts_for_both` | 74 | a fault of `train-76` alone, see "Tests that were changed" |
| 60 tests of `lint_…`, `lsp`, `loc_parity`, `mcp_unread` and others in one run, within one second | 65 | the disk of this container was full. They failed at their first write, after a few milliseconds. The run was ended; the renewed level was tested again |

## What could not be tried

- Nothing ran on macOS or Windows. Clippy for both targets is clean.
- `scripts/hostile-run.py` needs Docker, which this container does not have. The script was changed (see the table of faults), so its job in CI has the first word.
- A run of the whole workspace for `stack-65`, `stack-72` and `stack-73` on the published content. `stack-74`, which holds them, had one.
- The checks of CI on GitHub for these exact commits: #1068 (`stack-71`, fda3783c7) had 14 green, 28 skipped and no failed check, and was mergeable, when this was written. Nothing opened a pull request for the others.
- `linked::unix::a_disk_with_little_room_leaves_the_old_or_the_new_text` as a user that is not root (it mounts a disk with `sudo`). As root it passes.
- The tests that take a permission away ran as a user that is not root, on 65, 71, 73 and 74. Not on 72.

## Left behind

- `wip-joined`: the brief asks for its deletion at the end. #1073 was opened for it meanwhile, and deleting the branch would close that pull request, so it stays. Its content is the one of `joined`.
- `wip-joined-65` (9bda459af): an extra branch of this work with an old state of level 65. Nothing needs it. Deleting it was refused (HTTP 403), so someone with that right has to do it.
- `WRAP-UP.md` was pushed to `wip-joined` and to branches of batches. It asks for a clean end of the work, because the project is being paused. It is in no stack.

FIX READY 6dbf4e0f0b24628d45cf6fffe0467210f7868744
