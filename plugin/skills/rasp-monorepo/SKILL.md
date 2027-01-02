---
name: rasp-monorepo
description: Use rasp in a repository with several packages - pnpm, npm, yarn, bun, Cargo, go.work, uv, Nx or Turborepo. Use when asked which packages a change affects, to check or test only those, to run a task in every package, to add a package, or to give one package its own rasp rules.
---

# Monorepos

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

## See the packages

```sh
rasp workspaces
rasp workspaces --affected=origin/main
```

`--affected` lists the packages that changed since the ref and every package that depends on them. When every package is listed, a file for all of them changed, such as the lockfile or the root `rasp.toml`.

## Check only what a change can break

```sh
rasp fmt --check --affected=origin/main
rasp lint --affected=origin/main
rasp check --affected=origin/main
rasp run ci --affected=origin/main
```

- Exit `0`: the affected packages pass. Say that the others were not checked.
- Exit `1`: findings or a failed task. Repair the package that causes it, which may be one that the failing package depends on.
- Exit `2`: no workspace here, or git does not know the ref. Fetch it with `git fetch origin main`. In CI, check out the full history.

Every file of an affected package is checked, so old findings show up too. For only the files you touched, use `--changed=origin/main`. Name old findings, do not mix their repair into your change.

Before a release, run everything: `rasp run ci`.

## Run a task in every package

```toml
[tasks.build]
run = "npm run build"
deps = ["^build"]
workspaces = true

[tasks.test]
run = "npm test"
deps = ["build"]
workspaces = ["apps/*"]
```

`true` takes every package of `rasp workspaces`, also a crate or uv project at the root, but no root package.json. `"^build"` waits for `build` in the packages that this one depends on. `rasp plan build` shows the order, and `rasp run build#web` runs it for one package. A package without that script fails, so name only the packages that have it in `workspaces`. The cache of such a task sees the files of its own package and those of its `deps`. When it reads others, set `cache = false`.

## Rules for one package

A `rasp.toml` in the package adds to the one at the root, and the nearest one wins key by key. Do not turn a rule off in a package to hide what it finds there: show the user the findings.

## Add a package

```sh
rasp new package icons
```

It takes the scope, folder and language from the workspace. `--template` picks `ts`, `py` or `rust`, `--dir` another folder. `rasp workspaces` must list it afterwards.
