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
- `rasp cache clean` waits on Windows for a folder that another clean is removing at that moment, up to the second that a removal already waits. Until then Windows refuses to show such a folder.
- clippy names a package by a path that can be spelled in another way than in `cargo metadata`, on Windows with and without `\\?\`. Both are resolved before they are compared, because an error in one crate otherwise hid the build script that failed in another.
- When the build script of a package fails beside an error in a crate outside the workspace, the package is named with its build script, as on main, and not with the error it does not depend on.
- `rasp cache clean` empties the whole folder of `RASP_CACHE_DIR`, also of files that rasp did not write. Main does the same, so it is left for a change of its own.
- `a_page_that_a_script_leaves_late_does_not_pass_with_the_result_of_the_next_one` asked that every page fails, also one that leaves after Lighthouse has measured it. On a fast machine that page passes with its own result, which is right. The test now asks that a page either fails or holds its own findings.

# Choices made while main was merged into land-53

- The ports of main (`crates/rasp-ci`, `crates/rasp-rustfmt` and `crates/rasp-swift`) stay as released. What this branch adds was put on top of them, so `src/tools/rust_format.rs` is gone and its cases live in `src/tools/rustfmt.rs`.
- A Rust file that the `ignore` of a rustfmt config names is counted as skipped by design, as this branch does for every file that a setting leaves out.
- The time that the scripts of one workflow or Dockerfile share counts processor time, like every other limit on this branch, and wall time only for a run that was stopped. On a busy machine a file no longer runs out of time for work it did not do. The test of main spent that time with `sleep`, which now counts as nothing, so its slow scripts use one second of processor time each.
- A removal in the cache waits as long as on main, up to 5 seconds, also in the places where this branch added a wait.
- The line alignment that this branch added to range formatting wrote the line endings of the formatter into a file that mixes `\r\n` and `\n`. It now keeps the ending of each line, as main does.
- `a_file_edited_while_its_batch_runs_keeps_the_edit` used a fake Dart SDK on main and a fake rustfmt on this branch. Both languages are formatted inside rasp now, so the test uses a fake shfmt, which still runs as a batch.
- `.github/actions/parity-tools/action.yml` takes the Linux and macOS installs of swift-format and the line that puts Go on the path from main, and the Java of the runner from this branch.
- `/benchmarks/` was heavier than on main: 380 KB of HTML (47 KB with gzip) and 6,070 tags against 259 KB (38 KB) and 3,725. Scripts, fonts and images were the same, and the stylesheet about the same. All of it came from the tables of the wide benchmark, which now have a page of their own at `/benchmarks/wide/`, linked from the lead. `/benchmarks/` is now 252 KB (38 KB) with 3,726 tags, no heavier than main. The dots of the charts look the same.
- `rustfmt_parity` takes its files from the crates in `Cargo.lock`, so the crates of this branch brought in five files that the test of main had not seen. rasp does what `PARITY.md` describes in all five: it refuses two files where nightly rustfmt drops a `use` line with another `cfg` or moves a comment to another constant, keeps the imports of two macro calls, and gives the text of the first run where the next run of rustfmt rewrites the comments again. The test now knows these cases, each with a test of its own, and every limit is as on main.
- A Dockerfile with a suffix is recognized by the text in the editor again, as on this branch, and not only by the text on disk. Otherwise the language server never linted one that was empty when it was opened.
- Tests that replaced rustfmt, swift-format or hadolint with a fake one were changed, because rasp no longer starts them. `fmt_second_run` reads the kept results and the formatted text for Rust and uses a fake shfmt for the other config, `honest_formatters` covers the four formatters that still run outside rasp, and the language server test uses the built-in rules.
- A Rust file that is not UTF-8 ends `rasp fmt --check` with exit code 2, as every unchecked file does on this branch. The test of main asked for 0 or 1. Without `--check` it is still skipped with exit code 0.
- The cache key no longer reads `Cargo.toml` by value. Rust files are formatted inside rasp, and their key holds the settings themselves.

# Choices made while main with the built-in RuboCop cops was merged into land-53

- Main checks and formats Ruby inside rasp and keeps an installed RuboCop only for what the built-in cops cannot follow. That is taken as it is. What this branch had changed in the calls of RuboCop moved with them from `src/tools/ruby.rs` to `src/tools/rubocop.rs`: the limit counts processor time, options of the project that write or hide are dropped a second time, and output without RuboCop's own mark before the source is an error.
- Main refuses to run the RuboCop of `RASP_RUBOCOP` when the project passes options that write files or hide findings, and names the option. This branch ran it without them. The rule of main stays, because it says what was not followed and changes no file. The test of this branch now asks for that, and for the same options with the built-in cops, which format as if the options were not there.
- `rasp fmt --check` leaves an unreadable Ruby file unnamed only when the configuration leaves it out. The built-in reader of the configuration now answers that, and RuboCop only where it formats the file. Ruby scripts without an extension are covered too.
- A Ruby file for a newer Ruby than the configuration names ends `rasp fmt --check` with exit code 2, as every unchecked file does on this branch. The test of main asked for 0. Without `--check` it is still skipped with exit code 0.
- Tests of main that used Dart as the language without its program, and tests of this branch that used Ruby for it, now use Kotlin without Java, since both of the others are formatted inside rasp.
- `rasp watch` and the language server also follow `.standard.yml` and `.standard_todo.yml`.
- `rustfmt_parity` has the checks of both sides for a lost import and a moved comment, because they accept different cases.
