# LO2: what was still worth having from old branches about shell, Terraform, GitHub Actions, Dockerfiles, C, C++ and Protocol Buffers

Base: origin/main at 0f7815811; the old tests were judged on 027838e27. Branch: `leftover-shell-infra-c`. Before this lane, main had another REPORT.md (the evaluation report). Take this file out again and keep that one.

## Verdicts

- wip-wide-crashes-g3: done. Came over: nothing as code; its cases were run on main. Dropped: `shellcheck_heavy_script` (main has its own form in `tests/shellcheck_without_flow.rs`: SC2064 is kept, SC2071 is named "between variables", and every file that sources a heavy one is named; scripts that are too heavy only together are named and the run is incomplete, where the old branch linted the file alone), more time for large Java files (main names a file past the limit, and `[limits] timeout` is a setting), the text-block filter of checkstyle (the comparison with checkstyle passes on main), `go_tidy_order` and `jvm_collector` (same tests on main), the cfamily digest tests (main has equal ones), the rule of a broken reusable workflow (`a_broken_reusable_workflow_always_has_the_same_rule_and_place`), `eval/*.py` (main has a newer gate and sweep), `eval/wide.toml` (failures of old sweeps).
- wip-tools-batched: done. Dropped: `shell_groups` (replaced by `shell_sources.rs` and `shell_places.rs`), batch tests for terraform, tflint, mago, RuboCop and clang-format that need a fake external program (these tools are built in now), `rubocop_batch.rb` and the test that counts loads of a RuboCop plugin (same reason), `a_config_refused_in_one_folder...` (main reports it correctly).
- wip-bench-weak-spots-g2: done. Dropped: tests that need a fake tflint (built in), the tests about `java_lint_cache` and `lint_cache_race` (newer versions on main), `lint_tree` (replaced by `src/survey.rs`), Rust workspaces (main asks once for each and names one that cargo cannot read), `NOTES.md` (it describes programs that rasp no longer starts), the benchmark "long line", the typos tokenizer and its licence (all on main).
- triage-new-g3-10: done. Came over: a line break in the path of a Dart file, of a C file and of a Java file, a Java file with a colon in its name, a Kotlin file that overflows the stack of ktlint, a changed library and a changed settings file named by `SHELLCHECK_OPTS`. Dropped: `missing_tools` for Ruby and the globs of `needed.rs` (RuboCop is built in; 12 folder cases and 26 patterns gave the same as RuboCop 1.93.0), batches for Dart, PHP, Terraform and clang-format, `dart_copies` and `include_stamps` (built in or built anew), tests of `honest_strict`, `fmt_output_json`, `lint_python_findings`, `doctor_cli` and `format_parity` that fail because main chose otherwise later (unread files exit 2, a report file with `--fix` is refused, SwiftLint is managed by rasp), pages and eval scripts (newer on main).
- wip-wide-tools-clang: done. Came over: warnings about functions that only the includer of a header defines. Dropped: `.inl` files (main lints them through the files that include them and reports their findings there; it has the same tests with `.h++`), message sets and a package with the name of a message (main checks these files), a list of folders for the buf command line (built in), Dart runs (newer versions of the same tests are on main), unit tests of `workflow_uses` (covered by `tests/lint_actionlint_rule_names.rs`), `a_config_that_cannot_be_read_is_named`, missing imports and circles of imports (main reports them in other words).
- wip-wide-tools: done. An older state of wip-wide-tools-clang; the same came over and the same was dropped. Repeated names and numbers, circles of imports and missing imports were compared with buf: the same lines are reported, and the files that wait for them are named.
- wip-wide-tools-g3: done. Came over: all five tests that main did not have (false errors in a header that calls a function of its includer, the time limit of an includer, the count of files for each group of settings). Dropped: tests about a missing CUDA (main chose `cuda_files_get_no_error_when_cuda_is_missing`).
- wip-reconcile-3: done. Its missing test is on main as `a_header_that_promises_c_shows_its_c_errors_when_c_includes_it`; the others are there in a newer form.
- wip-shell-ready-2: open. Came over: the rules that keep `lint --fix` from changing what a script does, also for a shell that a settings file names, and linear time for many findings on one line. Dropped from these rules, because runs in bash, bash --posix, dash, ksh and mksh showed no difference: `:` and `[` after a variable, commands over several lines, `LINENO`, `${x^^}`, data after `exit` in a script that does not read its own file, `>o fi`. Left, on this branch only: the crate `crates/rasp-shell` (shfmt and ShellCheck built into rasp, more than 25,000 lines, with its recorded cases and `PARITY.md`, whose figures are 28,562 of 29,190 files formatted alike and 26 different), and the lint of shell scripts inside `.gitlab-ci.yml`, CircleCI configs, Makefiles, `package.json`, Markdown and composite actions (`src/tools/shell/{embedded,makefile,markdown,pipelines,text,yaml}.rs`, `tests/lint_scripts_in_other_files.rs`, 15 of 17 tests fail on main). Both are features and need a decision of the owner. The packaging, licence and site changes of the branch belong to that crate.
- wip-infra-ready-2: open. Came over: Protocol Buffers and Terraform files outside of the current folder, links to Protocol Buffers files, and cached pipeline steps that missed changes outside of their folder. Left, on this branch only: `buf breaking` with the setting `against` (`crates/rasp-infra/src/buf/breaking`, about 100 KB; main's `PARITY.md` says it is not a part), the rules of rasp across Terraform modules, such as `terraform/unknown-argument` and `terraform/unused-output` (`crates/rasp-infra/src/tflint/own`), the removal of unused locals by `lint --fix`, and `scripts/terraform-cross.py` and the `--breaking` part of `scripts/infra-parity.py`, which measure them. 40 of the 74 tests of its `tests/infra_lint.rs` still fail, nearly all because they need these features. Three of them do not: two are about links in or to a named folder outside of the project, and one expects that a `run` task which mentions rasp is cached by the whole project; see "Choices".

The heads that were judged: triage-new-g3-10 1ac946d69, wip-bench-weak-spots-g2 1e7059e9e, wip-infra-ready-2 ebadd3def, wip-reconcile-3 1b9270df8, wip-shell-ready-2 8d8e6d424, wip-tools-batched 3140be0de, wip-wide-crashes-g3 2648a7958, wip-wide-tools da7a9e8f2, wip-wide-tools-clang d3b3dd2bf, wip-wide-tools-g3 f1c1060e3.

## Faults and fixes, one commit each

1. `lint --fix` could change what a shell script does: backquotes with commands that `$(...)` reads differently, `$x` before a brace list, translated strings, scripts that read their own file. New `src/tools/shell/fixes.rs`; described in DIVERGENCES.md.
2. Findings of a Dart file with a line break in its path were lost.
3. A C header that calls a function of the file that includes it got a false compile error.
4. A header got false errors when its includer passed the time limit.
5. The note about missing C headers counted files of different settings together.
6. A C file with a line break in its path let rasp blame another file.
7. clang-tidy warned about a function without a definition in a header although an includer defines it.
8. A broken Java file with a colon or a line break in its path was not named.
9. One Kotlin file that overflows the stack of ktlint cost the results of all files beside it.
10. A cached `lint`, `fmt` or other built-in step with `cwd` in a folder stayed green after a change of a file above that folder, such as the `ruff.toml` or `.editorconfig` of the root, of a config that `rasp.toml` names, or of a related Terraform, Protocol Buffers, shell or C file elsewhere. New `src/pipeline/around.rs`; described on the pipelines page.
11. `rasp lint ../there` failed on `.proto` files ("had no .proto files"). They are now linted in the project that they belong to. A link to a `.proto` file outside of the project broke the same way; it is now linted where the link is, as buf does.
12. Terraform files outside of the current folder were left out when any folder above their project starts with a dot.
13. The fixes of 1 did not know the shell from `.shellcheckrc` or `SHELLCHECK_OPTS`.
14. Many ShellCheck findings on one long line took quadratic time in rasp: with 20,000 findings a debug build needed about 57 s, and now 40 s, of which ShellCheck itself takes 35 s.

One more commit adds two tests without a fault: a changed library and a changed settings file named by `SHELLCHECK_OPTS` are read again.

## Choices

- A step with its own `inputs` keeps exactly these. Without them, a step in a folder now also runs again when any file that lies directly in a folder above it changes. Scripts and pages there do not count, except the settings of Prettier, oxlint and oxfmt, so a settings script that imports another script from there is seen only when it changes itself.
- A `run` task with `cache = true` still covers only its own folder, as documented.
- Type-aware JavaScript rules can read files of other packages of a monorepo. The key of a cached step does not cover these.
- A named folder that is a link out of the project (`rasp lint lib`), and links inside of a named folder outside, are linted in the project where the real file is, and reported there.
- `rasp lint ../there` with a JavaScript file still ends with `PATH must not contain ".."` from the oxlint part. Not touched, it is outside of this lane.
- When a Kotlin batch crashes, rasp splits it as it does for a limit, so a crash costs a few more runs of ktlint.

## Conflicts to expect

- `wip-shell-docker-far` changes the same `2006 =>` arm of `keeps_meaning` in `src/tools/shell.rs` to leave `<<` alone. That rule is in `src/tools/shell/fixes.rs` here, so keep this side.
- Open pull requests #951, #931 and #812 touch `src/tools/proto.rs`, and #951 also `cfamily.rs` and the Dart files. #983, #984, #987, #908 and #931 touch `src/pipeline`. The changes here are small and mostly in new functions.

## Checks

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `cargo check --all-targets --target x86_64-pc-windows-msvc` pass on the last commit. The Windows check had no Windows SDK, so C files of dependencies that need `windows.h` were replaced by empty objects; all Rust code was checked.
- All 711 test programs of the workspace ran once on the base 027838e27, in two parallel parts, and the doc tests. One failure came from this branch (`sql_dialects`, a pipeline test) and is fixed; the test now passes unchanged. The other failures are not from here: `ruby_parity`, `ruby_unfollowed`, `ruby_lint_unchecked`, `ruby_missing_plugin`, `ruff_parity`, `fmt_js_unformatted` and `grep_parity` fail in the same tests on main in this container, `deadcode_*` needs knip and vulture, and `oxlint_parity` needs oxlint, which are not installed here.
- After that run the pipeline code changed and the branch moved to 0f7815811. Then 32 test files that use `rasp run`, `plan` or `ci` passed before the move, and on the last base all 40 files that this branch touches or that belong to the area. The whole workspace was not run again on the new base.
- Every new test ran 30 times on busy cores without a failure.
- The 29 test files that take a permission away, and the new pipeline, Protocol Buffers and Terraform tests, also ran as a user that is not root. All pass except `rustup_installs_no_toolchain_unless_asked`, which needs rustup in that user's home; it passes as root.
- `scripts/bench.py count` with the settings of CI: the largest change is +0.2 % (limit 3 %). It was measured before the last change of the pipeline key; no command that it counts uses that code.

## Not tried

- macOS and Windows were not run. The tests about line breaks in names, links and dot folders are the ones to watch there; those that need Unix are marked so.
- `rasp plan` on a very large monorepo was not timed: a lint step in a folder with Terraform, Protocol Buffers, shell or C files now reads all files of that kind in the repository once for each run.
- `wip-leftover-shell-infra-c` could not be deleted: the server refused it with HTTP 403. It holds the same code and an older REPORT.md, so it can be deleted.

FIX READY 7226b6c3c598811ccadacb70a5ce7b2483d488f3
