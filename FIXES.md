# Windows without a Windows machine (WIN)

Branch `windows-here`, from `train-ci-parts` at c1f7ce4. Work in progress; the last line `FIX READY` is still missing.

## Faults and fixes (one commit each)

1. `rasp lint --fix -`, `rasp lint --diff` and `rasp fmt --diff` turned the backslashes of the code itself into slashes: `"src\\app.py"` became `"src/app.py"` in the text that an editor writes back. Now only the paths in messages are changed. Tests in `tests/windows_paths.rs`, unit tests in `src/slash.rs`.
2. Three tests write a file named `nul.ts`, which Windows 10 keeps for a device (Windows 11 does not). They use `null.ts` now.
3. A hook with so many files that the script does not fit on a command line (32,767 characters) failed with a bare system error. Now it says what to do.
4. In a folder deeper than 258 characters, a tool (shfmt, ktlint, google-java-format) cannot start, and the message was `Invalid name (os error 123)`. Now it says why. The linters and formatters inside rasp work there.
5. The most serious: a path typed in another case (`rasp fmt src` for the folder `Src`) was not found by `files.exclude`, `.raspignore` and `.gitignore`, so excluded files were formatted. Now a named path gets the spelling it has on the disk.
6. `rasp deadcode` reported the functions of pytest (`test_index` in `tests/`) as unused, 40 of them in Flask 3.1.3, because the list of test folders was compared with backslashes. Vulture on Windows reports none.
