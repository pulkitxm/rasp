# L71: rust-lint-far, leftover-ruby-dart-rust-go and leftover-shell-infra-c in one batch

Base: origin/main. The batch started on 0f7815811 and contains ca7944cbe (#1017), which is main at the end.

## What went in

| Branch                     | Commit    | Left out                                                 |
| -------------------------- | --------- | -------------------------------------------------------- |
| rust-lint-far              | df7c764f6 | its last commit, which only puts a report into REPORT.md |
| leftover-ruby-dart-rust-go | 1f936c82e | the same                                                 |
| leftover-shell-infra-c     | 7226b6c3c | the same                                                 |

REPORT.md is the file of main, byte for byte. What the three reports promise and leave open is listed below, since their branches will be deleted.

## Conflicts and how both sides stay in force

- `tests/rust_unchecked.rs` and `tests/dart_parity.rs`: two of the branches added tests at the same place. All tests of both are kept.
- `tests/clang_tidy_headers.rs`, with the new main (#1017): the same. `a_function_that_only_the_includer_defines_is_no_warning_in_the_header` and `a_function_that_nobody_defines_stays_a_warning_in_a_header_of_the_header` stand beside the new tests of main, such as `the_macros_of_a_header_are_not_called_unused`.
- Files that more than one side changed and that merged by themselves were read again: DIVERGENCES.md, the guides for lint and fmt, `src/cli.rs`, `src/tools/mod.rs`, `src/tools/rust.rs`, `src/tools/cfamily.rs`, `src/tools/proto.rs`, `tests/proto_import_roots.rs`, `tests/clang_tidy_commands.rs`.

## The three points

1. **`rasp lint --diff`** printed findings of Rust and of the other languages without a diff, no diff, and ended with 0. It now names the files that `rasp lint --fix` would change and that it has no diff of, for each tool, and ends with 2. Choice: name them and do not print a diff, because the fixes of most tools are applied by the tool itself in several rounds, and a diff that differs from what `--fix` does would be worse than none. A file that `--fix` leaves alone (generated, `rasp-ignore`) is not named, and findings without a fix do not count. The fixers of RuboCop, SwiftLint and Dart are asked, so a finding that they would not correct does not count either. Checked by hand with Kotlin, PHP, Ruby, shell, SQL, Swift, TypeScript and Vue: every file that `--fix` changes is named. Tests: `tests/lint_diff_scope.rs`. Described in the lint guide (`--diff`, exit code 2).
2. **`rasp lint ../there` with JavaScript** ended with `PATH must not contain ".."`. rasp now gives oxlint the real path of the folder. A link in the last part of the path stays what it is, and settings files, ignore files and the paths in the output are those of the other languages. Tests: `a_script_above_the_folder_is_linted_like_every_other_file` in `tests/lint_explicit_paths.rs`, and unit tests in `src/canonical.rs` and `src/oxlint.rs`.
3. **The key of a cached lint step** read every Terraform, Protocol Buffers, shell, C and C++ file of the repository once per run. The digest of a file is now kept by path, size, times and inode in the cache of results that rasp has anyway, and is used again until one of them changes. A file that changed less than 2 seconds before it was read is read again, a link is read every time, and `RASP_NO_CACHE` turns it off. Tasks that start together share one look at the repository.

   On a repository with 50,000 files, 6,300 of them of these kinds, on 4 busy cores with release builds:

   |                                                          | time          | files read    |
   | -------------------------------------------------------- | ------------- | ------------- |
   | before (debug build)                                     | 640 to 800 ms | 12,592        |
   | after, first run                                         | 363 ms        | 6,300         |
   | after, `rasp plan a`                                     | 131 ms        | none of these |
   | main, which did not cover these files                    | 27 ms         |               |
   | `rasp files`, one look at the repository                 | 54 ms         |               |
   | `rasp plan` of a lint task of the whole repository, main | 801 ms        |               |
   | the same, this branch                                    | 691 ms        |               |

   What is left is one look at the repository and one `stat` for each related file. Choice: the own files of a task are still read in full, as on main, because `run` tasks with `cache = true` rest on them. Tests: four unit tests in `src/pipeline/around.rs` and `tests/pipeline_around.rs`.

## Faults found by the review, and fixes

1. **`rasp lint --fix` removed Rust imports that conditional code uses** (the fix of rust-lint-far went not far enough): after a bracket in a string or a comment, inside `cfg_if!` and `cfg_select!`, and when a `#[cfg(..)] mod x;` lives in another file. Commit "Keep Rust imports that conditional code uses ...". Tests: `a_rust_fix_keeps_an_import_that_conditional_code_uses_after_a_bracket_in_a_string`, `a_rust_fix_keeps_the_imports_of_a_file_with_a_conditional_module_in_another`, and unit tests in `src/tools/rust/conditional.rs`.
2. **Ruby**, commit "Keep code, comments and signatures beside a Ruby attr_writer ...":
   - `Style/BisectedAttrAccessor` deleted code, a comment or a `sig` beside the `attr_writer`. It corrects only a pair on lines of its own.
   - Swapping the branches of a condition could use a local name before it is set.
   - The check for a lost heredoc missed an opening that a correction replaces while its text stays.
   - `assert a == b` was rewritten by `Minitest/AssertOperator` although `Minitest/AssertEqual` is on. It is only reported then.
   - 16 new cases in `crates/rasp-ruby/tests/keep_code.txt` and `keep_code_corrected.txt`.
   - `crates/rasp-ruby/PARITY.md` now says that `.rbi` files are not read.
3. **Spelling**: a misspelled key in a unit test of rust-lint-far would have failed the spelling job of CI. It is `package.nosuch` now.
4. **A guarantee without a test**: places on a long line of a shell script are found without counting (leftover-shell-infra-c, fault 14). `many_places_on_one_long_line_are_found_without_counting_characters` in `src/tools/shell.rs` is new.
5. **A named pipe stopped a cached step for ever**: `rasp run lint` of a step in a folder waited when a pipe with the name of a shell, C, Terraform or Protocol Buffers file lay elsewhere in the repository. leftover-shell-infra-c brought this in, main ends. Found by the session behind `review-71-fixes`, reproduced here, and taken from there (647dc0ff3) as "Do not wait for a pipe beside the files of a step". Test: `a_step_in_a_folder_waits_for_no_pipe_beside_it`.

Seen and left as they are:

- `RSpec/AlignRightLetBrace`, which is off by default, and `Layout/SpaceInsideBlockBraces` undo each other for an empty `let(:a) { }`. rasp leaves the file and warns.
- `Sorbet/CheckedTrueInSignature`: the gem reports a wrong line, rasp the right one.
- 8,000 `let` and `before` in one RSpec group take 57 s in a debug build, 2,000 take 7 s.
- A plugin version that is only in `Gemfile.lock` and differs from the built-in one is not told.
- Many `SC2250` findings, a rule that is off by default, on one very long line still cost quadratic time in `src/tools/shell/fixes.rs`.
- `rasp lint --diff` starts the fixers of RuboCop, SwiftLint and Dart a second time, as `--fix` does. Without `--diff` nothing changes.

## The other batches

Each was merged with this branch in scratch (`git merge-tree`, heads of 27 December 00:20 UTC). Their tests did not run on the merged trees.

- **train-66** is in main as #1017 and so in this branch.
- **train-67**: this branch is gone, its content is on train-67-2 (02b0571da) and wip-land-67 (bcba41189), which conflict in the same files:
  - `src/pipeline/mod.rs`, `src/pipeline/cache.rs`: both sides widen the key of a cached step. Keep both: `ring.loaded.around.forget()` before `why_never`, `let near = around::of(node, ring.loaded, files)?;` beside its `around_step(..)`, and `.chain(near)` beside `.chain(around.into_iter().flatten())`. In `cache.rs` take its text and keep `all_inputs` and `digest` as `pub(super)`. The two overlap for the files directly above a folder, which is only a little more work. **Its `around_step` reads the whole project for a lint step in a folder on every run**, which costs more than what point 3 saves (about 800 ms for 50,000 files). To keep both the wider key and the low cost, let its `hash_files` ask `Around::digest` instead of `digest`.
  - `src/canonical.rs`: it adds `spelled`, this branch adds `without_parents`, at the same place, also in the tests. Keep both.
  - `crates/rasp-ruby/src/config/tests.rs`: new tests at the same place, keep all.
  - `site/src/pages/docs/pipelines.astro`: two new entries of the same list, keep both.
- **wip-land-68** (6c8c2a0dc, also land-68 at 99254c32d):
  - `src/tools/shell.rs`: `mod fixes;` and `mod other;` both stay. `keeps_meaning` is gone here, its rules are in `src/tools/shell/fixes.rs`. Take the call of this branch and put `&& !other::is_other_language(&source.text)` behind it. The new condition of 68 that a here-document between backticks stays belongs into the `2006` rule of `fixes.rs`: `!text.replace("<<<", "").contains("<<")`.
  - `DIVERGENCES.md`: take the text of this branch and add its words about here-documents and other languages.
  - `crates/rasp-ruby/src/config/mod.rs`: `absolute_path` and `absolute` at the same place, keep both.
- **wip-land-65** (9661a00fe):
  - `src/pipeline/cache.rs`: `all_inputs` returns `Result<Walked>` there. Take it, keep it `pub(super)`, and let `Around::files` use `.files` of the result.
  - `src/pipeline/mod.rs`: the field `around` of `Loaded` and its `configs` both stay, `forget()` stays before its new `content`, and `around::of` gets `&content.files`.
  - `src/tools/rust/as_text.rs`: keep the filter that leaves out `.toml` files and take `rasp_write::own_utf8(file)?`.
- **wip-land-63** (c3f1cda25):
  - `src/tools/java.rs`, `src/tools/kotlin.rs`, `format_groups` in `src/tools/mod.rs`, `tests/fmt_java_batches.rs`: 63 formats Java and Kotlin without a JVM and deletes this code, so its side wins. What this branch fixed there (a colon or a line break in the name of a broken Java file, a Kotlin file that overflows the stack of ktlint) is about messages of programs that 63 does not start any more. Run a broken `b:3.java` and `b\nc.java` once on the result.
  - `src/tools/mod.rs`, in `lint`: `let mut files_of_fixers = 0;` of 63 and the condition `if fix || options.diff` of this branch both stay.
  - `src/cli.rs`: keep the code of this branch that names the files without a diff, with `crash::once("oxlint", || Ok(setup.settle(oxlint::run(script)?)))?` of 63 as its first line.
  - `src/cli/again.rs`: take the line of 63 with the new name, `match oxlint::invocation(&script_args(&setup.extras.rest)) {`. `oxlint::parse` is private now.
  - `src/fmt/discover.rs`: 63 gives `read_biome` other parameters and notes. Take them, and call `merge_biome` of this branch where 63 still has `deep_merge`, or `useEditorconfig` in an extended file is lost.
  - `src/fmt/mod.rs`: `resolve_file` of this branch with the closing bracket of 63. `tests/fmt_cache.rs`: new tests at the same place, keep all.
  - `rasp.toml`, `fmt.ts`, `lint.ts`, `languages.astro`: long lines that both changed; both additions stay.
- **wip-land-69** (cbbf51764, also land-69):
  - `crates/rasp-ruby/src/cop.rs`: both sides changed the check for lost comments. This branch: `loses_code` (comments and here-documents) with `keeps_code`. 69: the check also holds for Layout cops and in `rasp fmt`. Keep `loses_code` and all below it from this branch, and take from 69 that a comment which is only `#` does not count (`comment.trim_matches(['#', ' ']).is_empty()`), in `loses_comment`; both `crates/rasp-ruby/tests/keep_code*.txt` and the tests of 69 must pass.
  - `DIVERGENCES.md`: the list of this branch and the sentence of 69 about Layout cops both stay.
  - `crates/rasp-ruby/src/config/tests.rs`: keep all tests. `languages.astro`: both additions.
- **wip-land-70** (c80fe5d3f):
  - `src/pipeline/mod.rs`: `.chain(around)` and `.chain(configs)` both stay.
  - `src/tools/shell.rs`: `mod fixes;` and `mod end_words;` both stay. `src/canonical.rs`: as with train-67. `lint.ts`: one long line, both additions.
- **review-71-fixes** (bddd1a664) is not in the list of this task. Another session reviewed this branch and put seven commits on top of its commit eeaadc5d6. The one about the pipe is in here too, with the same text, so it merges by itself. The other six are **not** in this branch and were not tested here: Rust traits and imports that only code for another system uses across files, and more cases of the RSpec and Sorbet cops in which a correction changes the program. They should land next. The only conflict is WORK-REPORT.md, of which that branch holds an unfinished copy: keep the file of land-71.

## The guarantees of the three branches, each with its test

rust-lint-far, all in `tests/rust_unchecked.rs` unless another file is named:

1. A file that generated code only embeds is not called checked: `a_file_that_generated_code_only_embeds_is_not_called_checked`, `src/tools/rust/as_text.rs`.
2. A dependency that cannot be chosen is told with its cause: `a_dependency_that_cannot_be_chosen_is_told_with_its_cause`.
3. A missing Rust target is named: `a_rust_target_that_is_not_installed_is_named_with_the_way_to_install_it`.
4. A finding without a place is told: `a_lint_level_for_an_unknown_lint_is_told`.
5. The lints of cargo for a manifest are findings: `a_lint_of_cargo_for_a_manifest_is_told`, `src/tools/rust/manifest_lints.rs`.
6. A file that two workspaces compile is named: `a_rust_file_that_is_left_to_two_workspaces_is_named`.
7. Good fixes stay when only a crate below is broken: `a_rust_fix_stays_when_only_a_crate_below_does_not_compile_with_its_own`.
8. Imports and `mut` that conditional code uses stay: `a_rust_fix_keeps_what_only_conditional_code_uses`, and the two new tests of this branch.

leftover-ruby-dart-rust-go:

1. Ruby corrections keep the program: `crates/rasp-ruby/tests/keep_code.rs`, `minitest_safety.rs`, `rspec.rs`, `sorbet_safety.rs`, `tests/ruby_fix_keeps_programs.rs`; `scripts/ruby-behavior.py` with 2,000 programs: 0 of 1,742 (seed 1) and 0 of 1,731 (seed 7) behave differently after `--fix`.
2. Five more plugins built in: `crates/rasp-ruby/tests/cops.rs`, `tests/ruby_built_in.rs`, `tests/ruby_parity.rs` against RuboCop.
3. Long Dart comments in linear time: `crates/rasp-dart/src/lint/comments.rs`.
4. Dart options files that include each other: `crates/rasp-dart/src/config.rs`.
5. A lost or moved Dart comment is noticed: `crates/rasp-dart/src/check.rs`.
6. The workflow that compares the Dart formatter starts only by hand. Read, not started.
7. The note about a newer Dart version comes once: `tests/dart_versions.rs`.
8. A missing dependency file of one Rust target: `a_target_is_asked_for_its_own_dependency_file` in `src/tools/rust/compiled.rs`.
9. The global config of shfmt is part of the cache key: `a_changed_global_shfmt_config_formats_every_script_again`.
10. Excluded Dart files are not counted: `files_that_the_analyzer_excludes_are_named_and_not_counted`.
11. The Biome settings: seven tests in `src/fmt/tests.rs`.
12. A nested Dart package that is not installed: `a_nested_package_that_is_not_installed_gets_a_notice_and_no_error`.

leftover-shell-infra-c:

1. and 13. `lint --fix` keeps what a script does, also for a shell that a settings file names: the seven `lint_fix_*` tests in `tests/shell_parity.rs`.
2. A line break in a Dart path: `a_line_break_in_a_path_never_costs_the_file_or_hides_it`.
3. A header that calls a function of its includer: `tests/clang_tidy_includers.rs`.
4. An includer past the time limit: `tests/clang_tidy_timeout.rs`.
5. C files with different settings are counted apart: `files_with_settings_of_their_own_are_counted_apart`.
6. A line break in a C path: `a_file_with_a_line_break_in_its_name_is_named_and_blames_no_other`.
7. A function that only the includer defines: `tests/clang_tidy_headers.rs`.
8. A broken Java file with a colon or a line break in its name: `a_broken_file_is_named_whatever_its_name_holds`.
9. A Kotlin file that overflows the stack: `a_file_that_overflows_the_stack_of_ktlint_costs_only_its_own_result`.
10. A cached step sees changes above and beside its folder: the three tests of the branch in `tests/pipeline_around.rs`, unchanged and still passing after point 3.
11. `.proto` files outside of the project: `tests/proto_outside.rs`.
12. Terraform files outside: `tests/terraform_outside.rs`.
13. Many findings on one long line: `many_places_on_one_long_line_are_found_without_counting_characters`. The branch had no test for it, this one is new.
14. Files that `SHELLCHECK_OPTS` names: `tests/lint_shellcheck_batches.rs`.

## What the three reports leave open

- Rust: warnings of cargo that are no lints, such as `unused manifest key`, are not reported. A procedural macro that ends the compiler gives a weak message. `--fix` takes back a whole package when no single file can be blamed. Files that another workspace compiles as a path dependency are called not compiled by their own package.
- For the owner: SwiftLint 0.65.1 ignores a whole list when `included`, `excluded` or a rule list holds an entry that is not a text; rasp ignores only that entry and warns (`an_empty_entry_does_not_empty_its_list`).
- For the owner: `wip-shell-ready-2` still holds shfmt and ShellCheck built into rasp (`crates/rasp-shell`) and the lint of shell scripts inside of GitLab, CircleCI, Makefile, `package.json`, Markdown and composite action files. `wip-infra-ready-2` still holds `buf breaking`, the rules of rasp across Terraform modules and the removal of unused locals. Do not delete these two branches before that is decided.
- A cached step with its own `inputs` keeps exactly these. Type-aware JavaScript rules can read files of other packages that the key of a cached step does not cover.

## What was tested

Linux x86-64, 4 cores, root, with the parity tools of CI (`scripts/install-managed-tools.sh` and the versions of ci.yml).

- Names of tests: 11,344 here. Nothing is missing of main (11,210), rust-lint-far (11,134), leftover-ruby-dart-rust-go (11,197) or leftover-shell-infra-c (11,148). Every changed test was read: none checks less than before.
- The whole workspace as CI runs it (`cargo nextest run --workspace --exclude 'rasp-oxc-*' --exclude rasp-oxlint --profile parts`, three parts): 9,177 tests, 9,176 passed at first. The one that failed is explained below and passes.
- `cargo test --workspace --no-fail-fast` on eeaadc5d6, with the doc tests: 9,178 passed, 0 failed, 13 ignored. This branch ignores no test that main runs.
- After that only the repair of the pipe came (3 files). It ran in 2,310 tests: all of rasp itself and every test file about pipelines, CI, caches, hooks, watch, workspaces and honest reports. All passed. clippy, `scripts/clippy-elsewhere.py`, the Windows check, the build without optional languages, the fuzz run, formatting, spelling and rasp on this repository ran once more after it. The instruction count was not repeated for it: no counted command uses that code.
- `cargo nextest run --locked --no-default-features --bin rasp`: 1,128 passed.
- As a user that is not root: `tests/honest_files.rs` and all other tests that change permissions, 109 test programs of `tests/` and `rasp-write`, and the unit tests of the cache, the audit, the managed tools, the hooks and the agents: 2,756 passed, none failed.
- 155 new or changed tests, and every test of a file whose shared cases changed, 154 on Linux: 30 times on idle cores and 30 times on busy ones (load 15 on 4 cores, beside a release build). No failure.
- The new tests of the repairs fail without them: a step beside a pipe hangs without its repair (shown by hand, ended after 15 s); `lint_diff_scope` (3 of 4, the fourth guards the old exit codes), `a_script_above_the_folder_is_linted_like_every_other_file` and the two of the Rust imports against a rasp from before the repairs; `a_file_that_did_not_change_is_not_read_again_by_a_later_run` with the kept digests turned off; the Ruby cases against the Ruby code from before the repair.
- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, the two clippy runs of CI, `scripts/clippy-elsewhere.py`: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean. The container has no assembler and compiler for Windows, so stand-ins made empty objects for the C parts of dependencies. All Rust code was checked.
- Instructions (`scripts/bench.py count`, built as in the job "No command gets slower"): at most +1.2 % (`lint warm`), +1.0 % `fmt warm`, all others within 0.3 %, the binary +1.0 %. The limit is 3 %.
- Fuzz of the formatters with 400 cases, as in CI: passed.
- Site build with Node 24: 262 pages. License, version, test-part and 253 eval tests, `rasp --deny-warnings`, `rasp fmt --check` and the spelling check on this repository: clean.

## Every test that failed, and why

- `oxlint::tests::a_long_list_that_oxlint_rejects_is_still_rejected`: my first version of point 2 made `oxlint::parse` accept `../x.ts`, which this test uses as a path that oxlint refuses. The test is unchanged. `parse` is strict again, and the callers use the new `oxlint::invocation`, which resolves the path first.
- `other_corrections_of_these_cops_are_applied`: once while I wrote the check for lost here-documents, which was too broad at first. It asks now whether a correction inserts one.
- The build without optional languages failed once, because its stand-in `src/oxlint_lean.rs` still had the old name.
- The spelling job of CI would have failed on a misspelled key in a unit test of rust-lint-far. The made-up key is now `package.nosuch`; the test checks the same.
- A first start of `cargo test --workspace` was stopped by hand: a shell starts background jobs with the interrupt signal turned off, and `a_timeout_and_a_signal_end_everything_the_audit_started` waits for that signal. With the usual signals it passes. The same happened to `cargo_ends_with_rasp_and_leaves_no_lockfile` in the report of leftover-ruby-dart-rust-go.

## What could not be tested

- macOS and Windows were not run, only linted and checked. To watch there: the tests about links and line breaks in names (marked for Unix where they need it) and `a_folder_above_is_the_real_one_and_a_missing_one_is_read_as_written`.
- The workflow for the Dart formatter was not started, as the rules ask.
- `dnf` of the container was broken (it needs Python 3.12). It was repaired with a wrapper outside of the repository, no test was changed.

LAND READY cb2db088bb0163b8860298e37554f681510b535c ca7944cbe4f393a94fe3f93e49071166b439d252
