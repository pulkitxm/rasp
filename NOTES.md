# Choices made while building train-05

These notes are kept here and not on train-05, so that they do not reach main.

- #876 on #875: `eval/test_gate.py` keeps the comparison tests and the checks of the known entries. The known entries moved to `eval/wide.toml`; all 247 of them are in the new `eval/repos.toml` with the same commits.
- #880 and #881 both made ShellCheck, mago, ktlint and google-java-format run on many files at a time.
  - ShellCheck runs as in #881 (staged copies, slow or crashing scripts isolated). `src/tools/shell_groups.rs` of #880 is gone.
  - mago, shfmt, terraform and the parallel look-ups and probes run as in #880.
  - ktlint and the Java linters take their batch sizes from #881 and go through `lint_chunks` of #880, which halves a batch that ran out of memory.
  - rustfmt, buf and Dart batches come from #881, RuboCop batches from #880.
- #882 on #880: the exact number of files Ruff could not format is now carried in `ruff::Formatted::failed` and `ruff_capture::Captured::failed`; the static counter of #880 is gone. Folders that cannot be read are not counted there, because #883 reports them itself.
- #882 on main: the walk keeps the hidden-folder rules of #856.
- #883 on #882: a run that left out, could not read or could not save any file is never remembered, and a remembered lint keeps how many Python and script files it held, so the counts of a repeated run are the same.
- #883 on #882: a remembered `rasp fmt` also keeps files whose formatter is missing and files left out by their name, so a repeated run reports them again.
- #883 on #880: the RuboCop batch reports a syntax error before it tries the second pass.
- #883 on #881: actionlint first runs again without ShellCheck's data flow, and only when ShellCheck is turned off for a file does it run without it from the start.

## Checks so far

- `cargo fmt --all --check` and the CI clippy command for the main crates pass on 4b13897.
- `python3 -m unittest discover -s eval` passes (133 tests).
- The whole Rust test suite is running, the test files these pull requests touch first; one expectation in `tests/lint_mixed.rs` was corrected.
- The whole suite ran once on 4b13897: 501 of 505 test programs passed. The four others: an expectation in `lint_mixed` and the meaning of an empty `rustfmt.toml` (rustfmt itself ends its search there, as #883 says) were fixed and pass; `ruby_batch` had only run out of time under load and passes; `hostile_trees` needs a user who is not root.
- The site builds, `rasp --deny-warnings` and `rasp fmt --check` pass on this repository.
- main moved on by seven commits (#360, #848, #783, #886 and others) and conflicts with this train in 18 files; the merge of main into train-05 is in progress. b64cb2d is the last finished state without it.
