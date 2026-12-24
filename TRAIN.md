# Train 08

#903 IN
#904 IN
#905 IN
#896 IN
#898 IN
#899 IN

All six are merged and pushed, with the last steps of #903 and #899 and with main at 93ea6f24c. Before those merges, fmt, clippy, the eval unit tests, the site build, the check of rasp on itself and the whole test suite with the parity tools of CI passed, apart from 4 tests of swift_parity that need a Swift toolchain. The checks run again on what changed, and the speed job of CI follows.

## How the pull requests were combined

- #904 holds the commits of #886, which main already has as one commit. The merge "Record that main holds #886 already" tells git so, and #904 then merges without a conflict.
- `NOTES.md` of #903 is not in the train, because main has no such file. It stays on the branch of #903.
- #903 and #905 each brought their own reading of `eval/wide.toml`. main's reading from #886 stays, which also covers the second run with one entry, so the "(second run)" copies are gone. The `tools` key of #905 is now compared with the tool of each message. A tool failure in the list needs `files` and `message`, or an `issue`.
- The entries of #905 in `eval/gate.toml` for sqruff are left out, because main reads those files since #886.
- #905 and #898 both changed how Dart files are given to `dart analyze`. The runs of #905 stay (one run for a package with the packages inside it, split when it needs too much). From #898 come `pubspec.yaml` and `analysis_options.yaml` as linted files, and hidden files and folders are left out unless they are named. A hidden folder that is named is a target of its own, as in #905. The tests of both follow that.
- #905 lets an oxlint config read packages of the workspace, and #896 changed how the answer of node is read. Both hold together.
