---
name: rasp-ci
description: Run a project's CI on this machine with rasp ci, import it from GitHub Actions, GitLab CI, a Makefile, justfile, Taskfile or package.json, and repair what fails. Use before a commit, push or release in a project with rasp, when hosted CI fails, or when asked to run CI locally or to add rasp to a workflow.
---

# CI on this machine

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command, update it.

## Run it

```sh
rasp ci
```

It runs the `ci` pipeline of `rasp.toml`, or `check`, `fmt` and `lint` when there is none.

- Exit `0`: every task passed.
- Too much output: `rasp run ci --quiet` prints one line per task.
- Exit `1`: at least one task failed. The output ends with the command that runs only that task. Repair the cause, run that command, then `rasp ci` again. When a tool or service is missing here, install it or tell the user: the code is not at fault.
- Exit `2`: it could not start. Read why.

## Import the CI the project has

```sh
rasp ci import --dry-run
rasp ci import
```

Show the user every line under `left out`: these stay on hosted CI. Read the tasks before you run them.

- The imported pipeline replaces the built-in one. Add `"check"`, `"fmt"` and `"lint"` to its `tasks`. The next import keeps them.
- A command that rasp does not know is left out. When it only checks, name it and import again:

```toml
[ci]
allow = ["grove"]
```

- After a workflow changes, import again. To keep your own version of a task, delete its `source` line.
- A job that needs a service is written as a task but kept out of the pipeline. Start the service, then run it:

```sh
rasp ci --job test
```

## Run it before every push

```sh
rasp hooks install --local-ci
```

Before a commit this runs `fmt --check`, `lint`, `spell` and `schema`, not `check`, on staged files; before a push the pipeline. A failing pipeline stops pushes: repair it first.

## Hosted CI

```sh
rasp init --ci github
```

This writes `.github/workflows/rasp.yml`, which runs the `ci` pipeline.

## Do not fake a pass

Do not take a task out of the pipeline, add `|| true`, narrow what it checks or skip a test because it fails. Only a task that can never run here may leave, and the user must know. When a failure was there before your change, prove it on a clean checkout and say so. When a tool or a file git ignores changed, run `rasp ci --force`.
