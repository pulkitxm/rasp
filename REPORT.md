# LO3: what was worth keeping of the old branches about Ruby, Dart, Rust, Go, missing tools and settings

Base: main at 0f7815811 (#1007), merged into this branch; the work began at 027838e27. Nothing was merged. For every branch the tests were listed that exist neither on main nor on a branch outside this list (129 lines, 13 branches), each was run against main or judged with the official tool, and code came over only for a fault that main still has.

## Verdicts

- wip-ruby-ready-2: done. Over: the cops of rubocop-rspec, rubocop-minitest, rubocop-sorbet, rubocop-rake and rubocop-shopify and the preset of rubocop-shopify without Ruby, with their safety tests; the check that several corrections together keep what a program does. Dropped: its rewrite of LiteralInInterpolation (wrong for `[__FILE__]` and a heredoc in an array), the higher opt-level of regex-automata in the dev profile, its entries in eval/gate.toml, all but one of its words in _typos.toml, the SQL part of its DIVERGENCES.md; THIRD-PARTY.md is replaced by the LICENSE files beside the crate.
- wip-ruby-together: done. Over: the test of the scripts of a Laravel Vite config (main passes it). Dropped: three edited_meanwhile tests, whose commands main tests in tests/edited_meanwhile.rs without depending on time.
- wip-wip-pr-fixes-1-g5: done. Over: two tests in tests/ruby_fmt_syntax.rs. Dropped: `syntax_newer_than_the_version...` and `a_file_read_as_the_newest_ruby...` (main names the TargetRubyVersion that is needed instead, on purpose), `a_syntax_error_that_comes_from_the_encoding...` (main shows the message of RuboCop), `a_ruby_file_that_does_not_parse...` (covered). The four faults that its ITS.md lists as open are fixed on main or are what RuboCop does.
- wip-dart-safe: done. Over: all 24 tests with their code. Dropped: packaging/licenses/ruff.txt (main collects the notices itself).
- fix-854: done. Over: the fix that treats a nested package without `pub get` as not installed, with its test, and the test of files that dart analyze skips beside a nested package. The rest of its code is on main.
- wip-wide-offline-g3-fixes: done. Over: the test of a crate that never built. Dropped: the tests that name whole folders (main names files one by one on purpose), the split of go vet command lines (main hands packages to go another way), `a_compiler_that_crashed...` (in trouble.rs of main), `a_failure_about_one_file...` (main puts the tool into the message).
- wip-wide-offline-g3-own-merge: done. Dropped: `a_folder_that_needs_a_missing_gem...` (main goes on to check that folder with the cops that load). Its other tests came to main with #1007 or pass there.
- train-13: done. Over: the fix for the dependency file of another target and its test, and the test of a clippy that stops after a fix. Dropped: the two vet tests of rasp-go (probed: main asks the installed Go for its tags and checks files outside the build alone), the partial naming tests, as above.
- train-29: done. Dropped: `only_a_library_or_a_build_script_stops_other_crates` (main decides it in harness.rs, tested in rust_unchecked.rs). Its other 766 tests and all its files are on wip-land-63, wip-java-wide and kotlin-wide, so one of these must stay until Java, Kotlin and the rest are in main.
- wip-linear-time-2: done. Over: the fix for the global config of shfmt. Dropped: the nested config and settings key tests (which files are formatted again, no result; a newer design is on linear-time-2, #748), `results_are_kept_when_their_tool_is_installed...` and `files_are_handed_over...` (speed only), `many_folders_ask_rustup_once...` (rustfmt is built in), `a_folder_named_like_markdown...` and the large SQL file (main formats both; newer tests are on linear-time-2).
- wip-missing-tools-honest-g2: done. Over: files that analysis_options.yaml leaves out are named; the buf case as a test. Dropped: the RuboCop and SwiftLint cases (main names these files and tests RuboCop's), the refused buf config (main fails), `one_config_answers_for_every_file...` (main reads .editorconfig again when its text changes), `an_excluded_list_that_swiftlint_cannot_read...` (see below).
- wip-reconcile-2-g2: done. Dropped: four fmt_missing_toolchain tests (missing_tools.rs of main decides these cases), `an_import_order_counts_only_after_google_java_format` (a newer version is on settings-fixes-2, #756).
- wip-settings-fixes-2: done. Over: the Biome settings, components and .editorconfig rules, the Laravel test. The other tests, and `extends` from node_modules, are on settings-fixes-2 (#756).

## Faults and fixes, one commit each

1. `rasp lint --fix` and `rasp fmt` could change what a Ruby program does when several cops corrected it. scripts/ruby-behavior.py with 2000 programs: 99 of 1742 valid programs differed on main, 0 now.
2. The cops of five more RuboCop plugins needed Ruby. They are built in.
3. Long comments of Dart code took quadratic time in the linter.
4. Dart options files that include each other were merged again and again; each is merged once and their number is limited.
5. The built-in Dart formatter compared too little of the comments to notice a lost or moved one.
6. A workflow compares the Dart formatter with dart format on public packages. It starts only by hand and was not started.
7. The note about a newer Dart language version came once per folder; files with an upper case extension were missed on Windows.
8. When the dependency file of one Rust target was missing, rasp read those of all targets and could call a file checked that nothing had read.
9. After a change of the global config of shfmt, `rasp fmt --check` went on to report the old result from the cache. Shown with shfmt 3.15.0.
10. Dart files excluded in analysis_options.yaml were counted as checked.
11. Biome: .editorconfig was followed without `useEditorconfig`, and delimiterSpacing, trailingNewline, allowWrongLineComments and maxSize were not. In 56 small projects against Biome 2.6.12 main differed in 37, now 11: in these Biome refuses the input, or rasp says that it does not follow `html.formatter.indentScriptAndStyle`.
12. A nested Dart package that was never installed failed the run with an error about its missing rules; it now gives the notice that a single package gets.

The second look found fault 12: some tests that were on other branches at first are on none now, because those branches were deleted. All 22 of these tests were compared with main again. The others have a new name or a newer version there (such as `a_missing_gem_leaves_its_files_alone_and_fails`, `formats_without_a_diff_program`, `text_that_squish_folds_is_laid_out`), were run by hand against this branch with the wished result (go vet and go mod tidy take turns, a RuboCop past its time limit gives exit code 2), or ask for something that main decided otherwise: the wording `only checked without types`, missing toolchains in fmt, and a folder named like Markdown. The order of warnings from a terraform that never settles no longer matters: rasp formats Terraform files itself.

Tests that main lacks but that a live branch outside this list has were left to that branch. The ones that matter are on linear-time-2 (#748), settings-fixes-2 (#756) and kotlin-wide, wip-java-wide or wip-land-63.

## Decision for the owner

- SwiftLint 0.65.1 ignores the whole list when `included`, `excluded` or a rule list holds an entry that is not a text; rasp ignores only that entry, warns, and has a test for it (`an_empty_entry_does_not_empty_its_list`). With `included: 2048` or `only_rules: [2, colon]` rasp then finds less than SwiftLint. Left as it is, because `--fix` must not touch files that the list excludes.

## Checks

- `cargo test --workspace` on the merged tree with the tools of CI: 715 test programs, 9029 tests, all passed. `cargo_ends_with_rasp_and_leaves_no_lockfile` failed once because the run was started with nohup, which hides the signal that it sends; it passes in the foreground. After that run only the commit of fault 12 was added; the Dart suites, its new tests, clippy, the Windows check and rasp on its own repository ran again.
- Every added test ran 30 times on busy cores: no failure.
- cargo fmt, clippy --all-targets with -D warnings, tests without default features (1100), doc tests, spelling, licenses.py --check, test_licenses.py, test_test_parts.py, the 253 eval tests, the site build, and rasp on its own repository: clean. The run without default features, the site build, the license, eval and doc tests were before the last merge of main.
- Windows: cargo check --all-targets for x86_64-pc-windows-msvc is clean. The C files of dependencies were replaced by empty objects, because the container has no Windows SDK. rasp-oxc-* and rasp-oxlint were checked without their tests, whose dependencies are not vendored; CI leaves them out too.
- Instructions against main (scripts/bench.py count, limit 3 %): at most +0.9 % (fmt warm), binary +1.0 %. Measured before main was merged.
- scripts/ruby-behavior.py, seed 1, 2000 programs: 0 of 1742 differ (main: 99); seed 2 on the final tree: 0 of 882.
- Dart formatter on 1021 packages of pub.dev against dart format 3.14.4: 52648 of 52657 files identical after pub get. One file differs (a fault of the SDK), two are refused because an ignore comment would move, six are refused by both. This is what PARITY.md says.
- As a user that is not root: tests/honest_files.rs (26) and 23 other suites that take permissions away. Three tests failed there: two because this container keeps its certificates below /root, one because the toolchain is there. They pass as root.

## Not tried

- Tests on macOS and Windows.
- The new workflow for the Dart formatter.
- Parity tests for tools that this container lacks return early.

FIX READY 1f936c82e34b7f31700c4af75cdc69f78c69883d
