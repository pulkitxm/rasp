# Notes on the tool failures of the wide sweep

Decisions of this lane, each made without asking:

- `wide-tools-g4` continues `wide-tools-g3`, which already holds `wide-tools`, `wide-tools-g2` and `wide-tools-clang`. The work on Checkstyle and PMD stays on `wide-tools-java-g3`, which has a pull request of its own.
- Commits carry the git identity of the machine they were made on, as the lane asks.
- With more than 256 scripts, ShellCheck gets the scripts that a batch reads from other batches as further inputs. They are found by the end of the path on a line with `source` or `.`. Of more than eight that fit, the nearest and the one named from the root are taken. A batch whose command would be too long is halved, down to 32 scripts, and then takes as many as fit.
- The cache of actionlint covers the scripts that a step reads. They are read from the lines of the workflow and from its parsed YAML, so a workflow that is not valid YAML is covered too.
- The result cache is off for ShellCheck and actionlint when `SHELLCHECK_OPTS` names files that rasp does not list.
- A `dart analyze` that ends with an error is split like one that needs too much memory, so one file is named and the others keep their findings. When no run of Dart works, the linter fails as a whole.
- An include that fits more than 64 files of a project is followed only to the nearest one.

Known and left as they are:

- A file that hadolint, ktlint, mago, RuboCop, SwiftLint, tflint, Clippy, `go vet` or lychee could not check is a warning, and `rasp lint .` exits 0. The honest-safe lane changes it.
- The known list has no `files` for a lost finding, because the report of the gate names at most five places for each rule.
