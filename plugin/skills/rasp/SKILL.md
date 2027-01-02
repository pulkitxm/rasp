---
name: rasp
description: Format, lint and check the files you changed with rasp and repair what it finds. Use after editing files in a project that uses rasp, before you finish a task, when asked to lint, format, spell check or fix code, or when a rasp hook reports findings. Not for setting rasp up or changing its rules.
---

# Clean up what changed

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

## When you edit files

Run these, or give them paths in place of `--changed`:

```sh
rasp lint --fix --changed
rasp check --fix --changed
rasp fmt --changed
```

They write files, apply only safe fixes and print what is left. `--changed` means since the last commit.

## Fix what is left

Findings end with a rule id. It says which command found it:

- `ruff/F401` or a bare `F401`: `rasp lint`. Explain it with `rasp lint --explain F401`.
- `oxlint/eslint/no-debugger` and other ids with a slash: `rasp lint`. The message says what to change.
- `custom/...` and ids with no slash, such as `debug-leftovers`: `rasp check`. Explain them with `rasp explain debug-leftovers`.
- `rasp spell --changed` lists misspelled words.

Fix the code by hand. Never turn a rule off, exclude a file or loosen a limit to get a green result. Only for a deliberate exception, silence that one line and rule, and tell the user:

- `rasp check`: `rasp-ignore debug-leftovers` in a comment at the end of the line
- `ruff`: `# noqa: F401`
- `oxlint`: `// oxlint-disable-next-line no-debugger` on the line above

## Before you finish

```sh
rasp fmt --check --changed
rasp lint --changed
rasp check --changed
```

- Exit `0`: no errors. Warnings, such as a `debugger` you forgot, do not fail: read them, and fix those in lines you wrote.
- Exit `1`: errors, or files to format. Fix them and run again.
- Exit `2`: something was not checked, such as a file that does not parse. This is not a pass: repair the reason, or tell the user.
- A `Skipped` or `warning` line names files that were not checked and why. When it names a command, such as `go mod download`, run it and lint again.

A rasp hook that ends with `+N more` has cut the list. Findings in code you did not touch: name them, do not fix them.

## Before a commit, a push or a release

```sh
rasp ci
```

It runs the project's CI here. When a task fails, fix the cause and repeat. `rasp tasks` lists other tasks, `rasp run` starts one.

The `rasp` MCP server has the tools `check`, `lint` and `format`, which take `changed: true`, and `explain` and `ci`.
