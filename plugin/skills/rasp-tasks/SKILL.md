---
name: rasp-tasks
description: Define and run tasks and pipelines in rasp.toml, with dependencies, a cache and parallel runs. Use when asked to add a build, test or release step to rasp, to replace npm scripts, make, just or a task runner with rasp, or when a rasp task is cached wrongly or never.
---

# Tasks and pipelines

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

## Look first

```sh
rasp tasks
rasp plan
```

`rasp plan` prints what a run would do, and why an `uncached` task is never cached. `run` means that it has not passed yet with these inputs. It runs nothing.

## Write them

```toml
[tasks.build]
run = "npm run build"
inputs = ["src/**", "package.json", "tsconfig.json"]
outputs = ["dist/**"]

[tasks.test]
run = "npm test"
deps = ["build"]
inputs = ["src/**", "tests/**", "package.json"]

[pipelines.ci]
tasks = ["check", "fmt", "lint", "test"]
```

- `check`, `fmt`, `lint`, `spell`, `env`, `schema` and `audit` are built in. Defining `[pipelines.ci]` replaces the built-in one, so list `check`, `fmt` and `lint` yourself.
- `inputs` must name everything the command reads, configs and lockfiles too. Without it a `run` task is never cached. When you are not sure, leave it out: a slow task is better than a wrong pass.
- `outputs` are what it writes. They come back from the cache.
- `deps` must pass first. Tasks that do not depend on each other run at the same time, so they must not write the same files.
- A task that publishes, deploys or talks to a server gets `cache = false`.

## Run them

```sh
rasp run test
rasp run ci
```

- Exit `0`: every task passed, now or from the cache.
- Exit `1`: a task failed. Its output is above the summary, and what depends on it is `skipped`. Repair the cause, not the task.
- Exit `2`: rasp could not start: no such task, an invalid `rasp.toml` or a circle in `deps`. The message lists the names it knows.

Run a new task twice. The second run must say `cached`. Then change a file it reads: it must run again. If it does not, `inputs` is incomplete.

`rasp run ci --force` runs everything again. Use it after you change something a task reads over the network or a file git ignores, such as `.env`, that `inputs` does not name.

Never make a task pass by adding `|| true`, dropping it from the pipeline or leaving files out of `inputs`.

For every key, setup tasks, reports and tasks in each package, read [keys.md](references/keys.md).
