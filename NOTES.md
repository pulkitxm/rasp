# Notes on the tool failures of the wide sweep

Decisions of this lane, each made without asking:

- `wide-tools-g4` continues `wide-tools-g3`, which already holds `wide-tools`, `wide-tools-g2` and `wide-tools-clang`. The work on Checkstyle and PMD stays on `wide-tools-java-g3`, which has a pull request of its own.
- Commits carry the git identity of the machine they were made on, as the lane asks.
- With more than 256 scripts, ShellCheck gets the scripts that a batch reads from other batches as further inputs. They are found by the end of the path on a line with `source` or `.`. Of more than 64 that fit, the ones the path names from the script and from the root are taken, and up to 64 of the nearest. A script behind a symbolic link is found through the link. The cache of ShellCheck keeps where each path of a `source` line leads, so it sees a link that comes, goes or points elsewhere. A batch whose command would be too long is halved, down to 32 scripts, and then takes as many as fit.
- The cache of actionlint covers the scripts that a step reads. They are read from the lines of the workflow and from its parsed YAML, and nothing is kept for a workflow that is not valid YAML, that names more than 20,000 paths on such lines or that names a script of more than 16 MiB. Only regular files are read: a step may name a device or a pipe.
- The result cache is off for ShellCheck and actionlint when `SHELLCHECK_OPTS` names files that rasp does not list. `.editorconfig` is part of the key for ShellCheck, which reads `shellcheck.*` settings from it since 0.12.0.
- A `dart analyze` that ends with an error is split like one that needs too much memory, so one file is named and the others keep their findings. When no run of Dart works, the linter fails as a whole.
- An include that fits more than 64 files of a project is followed only to the nearest one.
- `main` lints Protocol Buffers files in Rust now, so the modules of this lane that drove buf are gone and their rules live in `crates/rasp-infra/src/buf/guess.rs`. They apply only where no `buf.yaml` names the module; with one, rasp reports what buf reports.
- Without a `buf.yaml`, an import that is not below the guessed folder is looked up in the visible `.proto` files of the project by the end of its path. One file, or several with the same bytes, stands for the import. It fits when the importing file takes a name from it, or when its package is the folder in the import path, and then every error is reported. An error that is also there without any such file never counts against it. When it takes nothing from it and the import leads to an error, the import counts as unknown for that one file. With a build that adds imports this is a warning, and without one the file is a failure and the run does not pass. Both quote the first error and count the others. An unknown import behind another file is named for the files that can miss something by it: those that reach it through public imports, and those that set an option whose type is unknown.
- An unknown import does not leave its file unchecked. Every rule runs, and names that the file cannot find are not reported, because they can come from the import, which is what rasp already does for a buf dependency that is not downloaded. The exit code does not change for it, except in the case above.
- Bazel (`MODULE.bazel`, `WORKSPACE`, `WORKSPACE.bazel`) counts as a build that adds imports, like Maven, Gradle and sbt.
- Without a `buf.yaml`, two files that declare one name clash only if they are in one folder, if their packages put them below one source root, or if one file imports both, directly or not. The same holds for the number of an extension. Without this, each copy of a file in a repository of examples was an error.
- A `.h` with a C++ source of the same name beside it, and no `.c` of that name, is read as C++ first and as C second. When one of two readings of a header misses a file, the errors of the other one count.
- A C or C++ part that does not compile, on its own or through a file that includes it, is kept in the cache with its reason. A reason that comes from a time or memory limit is not kept, so the next run tries again.
- `wip-wide-tools` and `wip-wide-tools-clang` hold 15 commits that are not on this branch. Each was done again here in another form before, so they were not merged.
- `ci.yml` was not dispatched for this branch: one part of the task asks for it and another forbids workflow runs, and the stricter one was followed.

Known and left as they are:

- With `source-path=SCRIPTDIR`, a script that is read by another looks up its own `source` lines from the folder of the other. The cache of ShellCheck does not see a symbolic link in that folder that points elsewhere.
- A file that hadolint, ktlint, mago, RuboCop, SwiftLint, tflint, Clippy, `go vet` or lychee could not check is a warning, and `rasp lint .` exits 0. The honest-safe lane changes it.
- The known list has no `files` for a lost finding, because the report of the gate names at most five places for each rule.
- ShellCheck reads a script again for each script that sources it. More than 256 scripts that source each other in many ways take as long as ShellCheck does over all of them, which can be minutes. rasp 0.1.6 was faster there because it did not follow scripts across batches and gave false SC1091 and SC2154 findings.
- A glob that Dart cannot read in `analysis_options.yaml`, such as an unclosed `[`, makes `dart analyze` hang. Each run then ends at its time limit and the files are named as unchecked.
- An `exclude` that the root `analysis_options.yaml` takes from an included file does not apply in a nested package.
- clang-tidy with a `Checks` line that turns on no check gives no message.
- oxlint reports a file twice when a link to its folder is in the project.
- `rasp lint --no-cache` turns off only the cache of ruff. `RASP_NO_CACHE=1` turns off all of them.
