# Notes on running sqruff in its own process

Choices made when `main` was merged into this branch.

- SQL that is not UTF-8 stays a skip that names the file, as on `main`. The branch had made it an error for `rasp lint`.
- The branch's advice to set the right dialect after a failure is gone, because the message is the one of `main`. When no dialect is set, `main` prints a note that says how to set one. When the configured dialect is the wrong one, the message names that dialect and the line, and gives no advice.
- Every SQL file that cannot be checked ends the run with exit code 2, as on `main`, so the branch's separate list of lost files is gone.
- `Plan::switch` of `main` decides which engines are off. The branch's `engine_is_off` did the same and is gone. A file with sqruff off never reaches the helper process.
- The branch's batches for clang-format are gone, because `main` replaced that code.
- The helper process gets the SQL settings of the project with the first question that needs them and tells rasp which dialects it found, so a dialect found before a crash is still used after it.
- The test of a helper with little memory accepts a helper that the system aborts, because Rust aborts when it cannot allocate. It does not accept a helper that ends normally without an answer.
- The test with few open files allows 20 of them instead of 14, because a build that measures coverage keeps files of its own open. It still has 61 SQL files, so it fails if rasp keeps one file open per SQL file.
- `rasp fmt` counts a SQL file that an ignore file leaves out, as before, but no longer prints sqruff's own log line about it. That line advises an option of sqruff that rasp does not have, and `rasp lint` never printed it.
