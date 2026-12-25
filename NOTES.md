# Choices made while CI was fixed

- `tests/honest_languages.rs` failed because the job has Dart only in `RASP_PARITY_DART`, not on `PATH`. Since #928 a run that lacks a needed program fails and names it, and that is right, so the test was changed and not rasp. It passes the Dart of the job on as `RASP_DART`, and in CI it asks for every program.
- `tests/sql_crash.rs` runs rasp without `GITHUB_ACTIONS`, as the other tests do. In CI rasp also prints an annotation that names an example of the files left out, and the tests looked for those names in the whole output.
- `few_open_files_leave_no_sql_unchecked` failed when the test itself had been started with some files open. `rasp fmt` then reached the limit of open files for a moment and gave up on the files that it was reading or saving. A reader now waits up to a second for one to be free, and a writer tries again at the end, as it does on a full disk. The test also runs with five files held open.
- `eval/gate.toml` lists json-server as known for `fmt --check`. Its `views/index.html` is a template page that rasp does not format, and `check_fails_for_a_page_with_template_code` in `tests/fmt_unchecked.rs` asks for exit 2 there, so the gate was changed and not rasp.
- The worker of the language server lints in its own process on Windows too. `rasp lint` starts a second process there to rewrite the backslashes of its report, and that one did not know the unsaved text.
- `rasp fmt` does not enter folders that `.prettierignore` or `--ignore-path` lists. Those files do not cover Python, so the search for Python files and ruff still look into them, as before.
- A repeated `rasp fmt` takes its file list from memory. It walks the project again when a folder that was passed by is no longer listed.
