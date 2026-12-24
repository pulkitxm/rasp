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

## Progress

All checks passed before main moved. They run again on the merge with main.
