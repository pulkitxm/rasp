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
- On Windows `rasp lint` starts itself once more to write its paths with slashes. The server skips that step, because the second process would not know the unsaved text.
- A clippy or go vet run that is under way outlives an editor and a server that are both killed on macOS, which has no signal for the death of a parent. It ends when the tool is done.
- The server shows for a file what a run on the whole project finds in it. Naming an excluded file on the command line can find more, for example in files that `.eslintignore` lists.
- An open file goes by the `rasp.toml` nearest to it, as on the command line. The same config decides what the server skips, for text on stdin too.

Known limits:

- A selection of one item in a long Markdown list can change other lists nearby, because the growth of a selection goes in steps of four times the last one.
- On Linux and macOS, findings of ruff in a file with a backslash in its name are shown on the first line.
- Formatting a very large C header can take minutes, as with `rasp fmt`: the `xxhash.h` of zstd (262 KB) was not done after 100 seconds.
- The rules for Terraform and Protobuf are part of rasp but still read files from disk, so the server shows them on open and after a save only.
- `rasp lint` counts bytes instead of characters in the column of a syntax error in a script. The server's place is right.
- `rasp fmt` formats the Python in Markdown files that `[lint.python] exclude` of a `rasp.toml` in a subfolder names. Python files there are left alone. The server does what `rasp fmt` does.

Next steps:

- Publish the VS Code extension on the Marketplace, which needs the owner's account.
- An extension for Zed, which starts language servers only through one.
