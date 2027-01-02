# Work report: rasp in editors (EDT5)

Base: settings-with-review (de3b7e76). Work in progress.

## What was wrong and what changed (one commit each)
1. VS Code: `rasp.trace.server` wrote nothing. The messages now go to the output "rasp" of VS Code.
2. VS Code: "Restart language server" and a new `rasp.path` waited for ever for a program that never answers, and a server that failed at its first start and came up later stayed beside the new one, so findings showed twice.
3. All editors: when ruff refused `[lint.python]`, the editor showed only the first line, `invalid value '[lint]`, without the name of the wrong key.
4. All editors: `[spell] exclude` was ignored, so the editor showed typos that `rasp spell` leaves out.
5. All editors: about 40 config files that change findings were not watched, such as `.eslintrc.json`, `tsconfig.base.json`, `turbo.json` and `Gemfile.lock`. Findings stayed old until the next edit.
6. Site: the editor guide named only `rasp.path`. It now names every setting and command, and a test holds it to package.json.

## Open
- Measurements with the release binary and the last checks are running.
- Done with the release binary: ten minutes of typing in two projects (memory 28 MB, flat), 5 MB files, 125 real files against the terminal, VS Code, Neovim, Helix, 660 quick fixes, permission tests as a user that is not root.
- Left: instruction count, clippy for Linux and Windows, unit tests, the whole test suite.
