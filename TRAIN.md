# Train 03

Pull requests of train-03, one line each.

#809 IN
#812 IN
#813 IN
#816 CLOSE superseded by 2094812c3, already merged into main on its own
#839 IN
#848 CLOSE superseded by bbf3087cf, already merged into main on its own

## How the pull requests were combined

- #809 moved everything that runs an installed RuboCop from `src/tools/ruby.rs` to `src/tools/rubocop.rs`. The changes of #812 (save all corrections together) and #839 (spread large files over the batches) to that code were made in `rubocop.rs`.
- #812 and #813 both changed which Dart targets are analyzed. A package that holds other linted packages is analyzed in parts, as in #813, and its `pubspec.yaml` and `analysis_options.yaml` are always among them, so the findings of #812 are kept.
- #813 makes `pubspec.yaml` and `analysis_options.yaml` linted files. The Dart cache of #812 now stores their findings with every file they apply to, whether or not they were linted themselves. `the_results_of_a_package_serve_every_part_of_it` failed without this.
- #813 carried the first version of the pre-commit migration of #816. The version of #816 was taken, with the three things only #813 had: an entry that a shell reads in another way stays with pre-commit, a script without a folder runs from the root of the repository, and a known hook with its own `language` stays with pre-commit. The tests of both are kept.

- Main moved while the checks ran, so main up to 9198b0dd9 and the later heads of #812 (915e64ae0) and #813 (64ade02aa) are merged too. The known failures of the wide sweep of #839 and of main are both in `eval/wide.toml`. Entries of #839 for a second run went where the entry of the first run covers it, as main now matches both. The four repos whose SQL ansi could not read are no longer listed in `eval/gate.toml`, because main reads them since #886.

- Main at 93ea6f24c has one more commit, #906, which only changes workflows. It merges without conflicts and is not in the train.
- The heads ad8235e6a (#809), 5c3d0ebec (#812), 0152c5824 (#813) and 5c9669425 (#839) appeared during the last checks. They only merge main into each branch, with the same outcome as the merge of main in the train, so the train holds all their changes. For #813 the train also keeps its three additions to the pre-commit migration, which its own merge of main dropped.

TRAIN READY 3eb4af60340ff994a2e1a73a38f79e0203c26913
With Rust 1.101.0: `cargo fmt --all --check` ok; `cargo clippy --workspace --all-targets --locked --exclude 'rasp-oxc-*' --exclude rasp-oxlint -- -D warnings` ok; `cargo clippy --locked -p 'rasp-oxc-*' -p rasp-oxlint -- -D warnings` ok; every binary of `cargo test --workspace --locked`, with the Dart, RuboCop, ShellCheck, knip, vulture, prettier, ripgrep, ruff and oxlint versions of CI: 527 of 529 ok, and in the other two one test each fails only in this container and passes outside its limits (`helper_memory_limit` needs an init that reaps killed processes, `hostile_trees` needs a user that is not root); `cargo test --locked --test fuzz_fmt` with PROPTEST_CASES=400 ok; `python3 -m unittest` in eval ok (110 tests); `npm ci` and `npm run build` in site ok (254 pages); `rasp --deny-warnings` and `rasp fmt --check` ok; typos and `scripts/check-version.sh` ok. Before main was merged: `cargo test --locked --no-default-features --bin rasp` ok (633 tests) and `scripts/bench.py count --limit 3` ok (from -55.3% for start to +0.2% for fmt, binary +3.0%). Only `eval/test_gate.py` changed after the test build, by its own format. Not run here: Windows and macOS, the tests that need the parity tools not listed above.
