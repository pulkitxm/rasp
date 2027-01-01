---
name: rasp-migrate
description: Move a project to rasp from Prettier, ESLint, Biome, ruff, Black, isort, Flake8, husky, lint-staged, simple-git-hooks, lefthook or pre-commit without losing a rule. Use when asked to replace, switch from or drop one of these for rasp, or to import their config.
---

# Move to rasp

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

Start from a clean work tree. Delete nothing until rasp gives the same answer on the same commit and the user agrees.

## 1. Know where each config goes

The goal is one `rasp.toml` for the whole project:

- Prettier and the formatter settings of Biome: `[fmt]`
- oxlint, ESLint and the lint rules of Biome: `[lint.javascript]`
- actionlint: `[lint.actions]`
- typos: `[spell]`
- knip and depcheck: `[deadcode]`
- Black, isort and Flake8: ruff's config, which stays in `ruff.toml` or `pyproject.toml`

Keep `.editorconfig`: editors read it, and so does `rasp fmt`.

## 2. Move them

The command compares the findings before and after. When they differ, it says how and keeps the old file:

```sh
rasp config migrate --dry-run
rasp config migrate
```

Tell the user about every `not imported` line. `Found no` means there is nothing to import. An `eslint.config.*` file needs the project's dependencies installed first. For Biome's lint rules and plugins with no counterpart, read [tools.md](references/tools.md).

## 3. Compare

Run both on the same commit and explain each difference:

```sh
rasp fmt --check
rasp lint
```

- Exit `1`: files to format or lint errors. Exit `2`: something was not checked.
- A rule only the old tool has stays there, as a task of the `ci` pipeline. Never drop it silently.
- Files the old tool never read, such as YAML, Markdown or SQL, are not a difference. Ask whether to format them or name them in `.raspignore`.
- Commit a first `rasp fmt` alone, and only when the user wants it.

## 4. Move git hooks

Show the user what the first command prints. The second one deletes the old hook config, so run it once the user agrees:

```sh
rasp hooks migrate --dry-run
rasp hooks migrate --remove-sources
rasp hooks install
rasp hooks list
```

- A command of a tool you remove, such as `pretty-quick` or `lint-staged`, is kept as it was. Change it to `rasp fmt {staged_files}` or `rasp lint {staged_files}`.
- Exit `1` with `kept existing hooks`: an old script is in the way. `rasp hooks install --force` keeps it as `.pre-rasp`.

## 5. Move CI

```sh
rasp run ci
rasp init --ci github
```

Make the first exit `0` before you add the workflow.

## 6. Remove the old tools

When the user agrees, delete the configs that were fully imported:

```sh
rasp config migrate --remove-sources
```

Then remove the old packages, scripts and CI jobs, and check again.
