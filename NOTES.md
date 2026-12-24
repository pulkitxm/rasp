# Notes on the language server

Choices made while finishing `rasp lsp`:

- Main gained its own range formatting while this branch had another one. Main's rule stays: a selection grows until formatting the result again gives the formatted file. The letter by letter alignment of this branch is kept as a first try under the same proof, in `src/fmt/aligned.rs`, because without it one line of a file with many one-line CSS rules formatted the whole file. It is not used for YAML or front matter, where main keeps neighboring lines together.
- Every check of an open file runs in a short-lived child process that is started ahead of time, not in the server. A crash or a time limit then costs one check, and the release profile keeps `panic = "abort"`.
- Linters that are separate programs read the file on disk, so they run on open and on save only.
- A file that a run on the whole project would skip is neither shown as clean without a word nor formatted: the server says so in its log.
- The server shows for a file what a run on the whole project finds in it. Naming an excluded file on the command line can find more, for example in files that `.eslintignore` lists.

Known limits:

- A selection of one item in a long Markdown list can change other lists nearby, because the growth of a selection goes in steps of four times the last one.
- On Linux and macOS, findings of ruff in a file with a backslash in its name are shown on the first line.
- `rasp lint` counts bytes instead of characters in the column of a syntax error in a script. The server's place is right.

Next steps:

- Publish the VS Code extension on the Marketplace, which needs the owner's account.
- An extension for Zed, which starts language servers only through one.
