---
name: rasp-setup
description: Set rasp up in a project that does not use it yet. Use when asked to add, install, adopt or try rasp, or to give a project one tool for formatting, linting and checks. When the project already has a formatter, a linter or git hooks to replace, use rasp-migrate after the first step.
---

# Set rasp up

rasp works without a config. Do not write one first.

## 1. Install it

```sh
rasp --version
```

When it is not found, ask before you install for the whole machine:

- Node project: add the package `@pulkitxm/rasp` as a dev dependency, then `npx rasp`
- Python project: `uv add --dev rasp-cli` or `pip install rasp-cli` in its environment
- any machine: `brew install pulkitxm/tap/rasp`, `cargo install rasp-cli --locked`, or `curl -fsSL https://rasp.pulkit.page/install.sh | sh`

## 2. See what it finds

These change nothing:

```sh
rasp check
rasp lint
rasp fmt --check
```

- Exit `0`: nothing to repair. Exit `1`: findings. Exit `2`: something could not be checked. Read the reason first.
- A `Skipped` line that names a command, such as `go mod download`, means these files were not linted. Run it and lint again.
- rasp also covers languages the project never checked, such as YAML and Markdown. Ask before you format those.
- Settings belong in `rasp.toml` alone. When the project has a config of Prettier, Biome, ESLint, oxlint, typos, actionlint or knip, or hooks of husky, lint-staged, lefthook or pre-commit, go on with the `rasp-migrate` skill, which moves them there.

## 3. Repair the findings

```sh
rasp fmt
rasp lint --fix
rasp check --fix
```

Commit the first format of a whole repository alone, and only when the user wants it. Fix the rest by hand. When there are too many, tell the user how many and which rules. Do not turn rules off or exclude folders to shorten the list.

## 4. Keep it clean

Offer these:

```sh
rasp init --local-ci
rasp init --agents
rasp init --ci github
```

- `--local-ci` is for a project that has CI. It turns that into tasks in `rasp.toml` and installs git hooks that run them before a commit and a push. The new `[pipelines.ci]` replaces the built-in one: add `"check"`, `"fmt"` and `"lint"` to its `tasks`.
- `--agents` gives coding agents hooks and an MCP server.
- `--ci github` is for a project without CI. It writes a workflow that runs the `ci` pipeline.

## 5. Check the result

```sh
rasp ci
git status --short
```

`rasp ci` must exit `0`. On `1`, repair what failed, or say which tool this machine lacks. Show the user the changed files. `.rasp/cache/` belongs in `.gitignore`.
