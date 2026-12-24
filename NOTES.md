# Notes on the language server

Choices made while finishing `rasp lsp`:

- A selection grows until formatting the result again gives the formatted file. An alignment letter by letter is tried first under the same proof, in `src/fmt/aligned.rs`, because without it one line of a file with many one-line CSS rules formatted the whole file. It is not used for YAML or front matter, where neighboring lines stay together.
- Every check of an open file runs in a short-lived child process that is started ahead of time, not in the server. A crash or a time limit then costs one check, and the release profile keeps `panic = "abort"`.
- Linters that are separate programs read the file on disk, so they run on open and on save only.
- A file that a run on the whole project would skip is neither shown as clean without a word nor formatted: the server says so in its log.
- `rasp lint` counts the columns of JavaScript and TypeScript in bytes, as oxlint does. The server places these findings by their offset, so the editor marks the right word also after characters of several bytes, and `scripts/lsp.py compare` converts the columns.
- An edit that cuts a character in two, or that adds half of one to a part of the file, is not guessed: the server asks to open the file again, because a wrong guess would put wrong text into the next fix.
- A selection in a file with Windows line endings keeps them. `rasp fmt` on the whole file still writes the line endings of the config.
- `rasp fmt --check` exits with 2 for text on stdin that it cannot read. For files on disk it still prints a warning only, as the docs say.
- A clippy or go vet run that is under way outlives an editor and a server that are both killed on macOS, which has no signal for the death of a parent. It ends when the tool is done.

Next steps:

- Publish the VS Code extension on the Marketplace, which needs the owner's account.
- An extension for Zed, which starts language servers only through one.
