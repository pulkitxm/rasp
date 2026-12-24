# Notes on the weak spots lane

## Decisions

- The git identity of the working copy is kept as it is.
- One walk of the tree now serves every part of `rasp lint`. The older walk, one for each kind of file, is still used when the single walk cannot tell which languages a plain walk would find: a hidden file that an ignore rule may bring back, or a vendored folder that was left out.
- The JSON that rasp reads back from oxlint is written by rasp's own renderer, because the one in `oxc_diagnostics` counts lines from the start of the file for every finding. `tests/lint_json_positions.rs` compares both on every short text made of letters, line endings and multibyte characters.
- Three rules built their default patterns on every start although nobody had turned them on. They now build them on first use.
- `seize` is a direct dependency only to register its memory barrier while the process has one thread. Later the kernel has to wait for every thread, which costs milliseconds.
- Running several files through one call of shfmt, mago, rustfmt, ktlint, clang-tidy or ShellCheck is left to the lanes that own those tools.
