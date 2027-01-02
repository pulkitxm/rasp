---
name: rasp-setup
description: Set rasp up in a project that does not use it yet. Use when asked to add, install, adopt or try rasp, or to give a project one tool for formatting, linting and checks. When the project already has a formatter, a linter or git hooks to replace, use rasp-migrate after the first step.
---

# Set rasp up

rasp works without a config. Write none first.

## 1. Install it

```sh
rasp --version
```

Not found? Ask before you install:

- Node project: add the package `@pulkitxm/rasp` as a dev dependency, then `npx rasp`
- Python project: `uv add --dev rasp-cli` or `pip install rasp-cli` in its environment
- any machine: `brew install pulkitxm/tap/rasp`, `cargo install rasp-cli --locked`, or `curl -fsSL https://rasp.pulkit.page/install.sh | sh`

## 2. See what it finds

```sh
rasp check -q
rasp lint -q
rasp fmt -l
```

They print counts and files to format. Without `-q` they also list findings and files that were not checked. Name one folder for fewer.

- Exit `0`: nothing to repair. Exit `1`: findings. Exit `2`: something could not be checked. Read why.
- A line that names a command, such as `go mod download`, means files were not linted. Run it and lint again.
- Ask before you format languages the project never checked, such as YAML and Markdown.
- Settings belong in `rasp.toml` alone. A config of Prettier, Biome, ESLint, oxlint, typos, actionlint, knip, husky, lint-staged, lefthook or pre-commit: the `rasp-migrate` skill moves it there, and Black, isort and Flake8 to the config of ruff.

## 3. Repair the findings

```sh
rasp lint --fix
rasp check --fix
rasp fmt
```

Keep this order: a fix can leave a line unformatted. Commit the first format of everything alone, and only when the user wants it. Then run the tests: `rasp fmt` also formats fixtures. Restore those that break one and list them in `.raspignore`. Fix the rest by hand, or tell the user how many. Do not turn rules off.

## 4. Keep it clean

Offer these:

```sh
rasp init --local-ci
rasp init --agents
rasp init --ci github
```

- `--local-ci` is for a project that has CI. It imports that as tasks in `rasp.toml` and installs git hooks. The new `[pipelines.ci]` replaces the built-in one: add `"check"`, `"fmt"` and `"lint"` to its `tasks`.
- `--agents` gives coding agents hooks and an MCP server.
- `--ci github` is for a project without CI. It writes a workflow for `rasp ci`.

## 5. Check the result

```sh
rasp ci
git status --short
```

On an exit other than `0`, repair what failed, or say which tool is missing. Show the user the changed files.
