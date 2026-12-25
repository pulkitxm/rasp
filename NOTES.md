# Choices made while CI was fixed

- `tests/honest_languages.rs` failed because the job has Dart only in `RASP_PARITY_DART`, not on `PATH`. Since #928 a run that lacks a needed program fails and names it, and that is right, so the test was changed and not rasp. It passes the Dart of the job on as `RASP_DART`, and in CI it asks for every program.
- `tests/sql_crash.rs` runs rasp without `GITHUB_ACTIONS`, as the other tests do. In CI rasp also prints an annotation that names an example of the files left out, and the tests looked for those names in the whole output.
- `few_open_files_leave_no_sql_unchecked` failed when the test itself had been started with some files open. `rasp fmt` then reached the limit of open files for a moment and gave up on the files that it was reading or saving. A reader now waits up to a second for one to be free, and a writer tries again at the end, as it does on a full disk. The test also runs with five files held open.
- `rasp fmt` does not enter folders that `.prettierignore` or `--ignore-path` lists. Those files do not cover Python, so the search for Python files and ruff still look into them, as before.
- A repeated `rasp fmt` takes its file list from memory. It walks the project again when a folder that was passed by is no longer listed.

# Choices made while main was merged into land-52

- The merge was made against the head of #929, whose tree is the tree of main, because main holds squashed commits and git finds the right common base only in the history of #929. The merge commit names main as its parent.
- Every file or project that a linter could not check is a failure and ends with exit code 2, as on this branch. Tests of main that asked for 1 now ask for 2. A warning about a part of a setup that is not used stays a warning and does not change the exit code.
- A file that waits for something that is not there by design is counted as skipped, and alone it ends with exit code 0: a Protobuf import that only the build adds, CUDA and ROCm sources without their toolkit, and an `.h++` or `.cuh` file that no source includes.
- A Protobuf import that could be one of several files, a file that needs two copies of one name, and a part that does not compile in the source that includes it either are failures.
- A Dart file that is not UTF-8 is a failure when the Dart SDK runs, since Dart reports nothing for it. Without an SDK it is counted as skipped, like every other text that is not UTF-8.
- clippy keeps the reasons of this branch, such as `src/b.rs:2:5 has an error that stops it: mismatched types`, and names the package as main does. When the error is shown in the same run, the files behind it are counted as skipped and the finding decides the exit code. When the rule of that error is turned off, the package is a failure.
- The same reason of cargo is named once for a workspace and its members, and again for another workspace.
- Tests with a fake cargo pass `cargo metadata` on to the real one, because rasp now reads the targets of a package from it.
- `rasp lint /dev/stdin` and other named streams are read, as on main. A named pipe or a device in a project is refused, as on this branch.
- ShellCheck runs as on this branch. A script that makes it crash is named, and a script that needs too much is remembered, as on main.
- `rasp lint --fix` on stdin refuses a report file, as on main, because the fixed input and the report cannot both be complete. The test of this branch that wrote one now asks for the report without `--fix`.
- The known lost findings that main added to `eval/wide.toml` have no `count`. The gate takes such an entry as one without a limit, and `eval/test_gate.py` checks a count only where there is one, because the numbers were not measured here.
- A script counts as sourcing another one only when the `.` stands where a command can stand, so `tar -c . heavy.sh` no longer says that it sources `heavy.sh`.
- `src/tools/shell_sources.rs` keeps the library of land-52 in place of main's `Sources`. Main's unit tests of the path lookup were ported onto it. Those of `heard`, `not_followed` and the question asked to ShellCheck went away with the functions they tested, and `a_source_path_among_the_options_is_read` covers the options of ShellCheck.

# Choices made while the speed job was fixed

- The numbers were taken with the build of the speed job in `ci.yml`: no link-time optimization, one codegen unit for `rasp-cli`, and aligned literals. That is the build the limit of 3% is applied to.
- The folders that ruff linted are resolved only when a line about left out folders or an excluded target asks for them. Most runs never ask.
- `rasp fmt` no longer parses a kept output line as a summary when it cannot be one, because a summary starts with a number. Main did that work too, so the warm Python format is now below main.

# Choices made while the last failures of land-52 were fixed

- A run that waits for the lock of a tool install takes over the failure of the run before it only when that failure was written during the wait. The lock can be busy for a moment for another reason, such as a child process that has just been started, and an old failure in the file then stopped a new install.
- `rasp cache clean` waits on Windows for a folder that another clean is removing at that moment, up to one second. Until then Windows refuses to show such a folder.
- clippy names a package by a path that can be spelled in another way than in `cargo metadata`, on Windows with and without `\\?\`. Both are resolved before they are compared, because an error in one crate otherwise hid the build script that failed in another.
- When the build script of a package fails beside an error in a crate outside the workspace, the package is named with its build script, as on main, and not with the error it does not depend on.
- `rasp cache clean` empties the whole folder of `RASP_CACHE_DIR`, also of files that rasp did not write. Main does the same, so it is left for a change of its own.
- `a_page_that_a_script_leaves_late_does_not_pass_with_the_result_of_the_next_one` asked that every page fails, also one that leaves after Lighthouse has measured it. On a fast machine that page passes with its own result, which is right. The test now asks that a page either fails or holds its own findings.

# Choices made while main was merged after #953

- Rust, Swift, GitHub Actions and Dockerfiles are handled by the ports of main, Dart, SQL and PHP by the code of land-52. `src/tools/rust_format.rs` and the search for an installed rustfmt are gone, with the tests that needed a replaced rustfmt or swift-format.
- A Rust file that `ignore` in the rustfmt config leaves out is still named with that reason, as before the merge. The port of main returned such a file as formatted without a word.
- `rasp fmt --check` exits 2 when a Rust file is not UTF-8. The tests of main expected 0 or 1 there, but a file that was not checked must not pass.
- The new linters read a file through `rasp_write`, so they see the text of an editor and the file on disk in the same way as the rest of rasp.
- The table of the wide benchmark has a page of its own, `/benchmarks/wide/`. With it the benchmarks page scored 94 on mobile, below the budget of 95.
- The scripts of one workflow or Dockerfile share a limit of four times `timeout`. It counts the processor time of shellcheck, as every other limit of rasp does, so a busy machine does not change the result.
- `rasp lint --fix` leaves a Swift file alone that was edited while rasp fixed it. The port of main wrote over the edit.
- `rasp lint /dev/stdin` always goes to ruff, also beside files of another language, and rasp does not open the stream before ruff does. On macOS every open shares one read position, so a look at the first line made the lint pass without reading anything.
- The editor names a file as seen from the real folder of the project, because oxlint refuses the main config of a project that is reached through a link.
- `rasp-ci` and `rasp-swift` ask for Rust 1.100, like rasp itself.
