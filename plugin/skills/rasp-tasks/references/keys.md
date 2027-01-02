# Keys of tasks and pipelines

## `[tasks.<name>]`

| Key           | Meaning                                                                                                              |
| ------------- | -------------------------------------------------------------------------------------------------------------------- |
| `run`         | A shell command, run with `sh -c` in the project root                                                                |
| `shell`       | `sh`, `bash` or `pwsh`                                                                                               |
| `step`        | A built-in step instead of `run`: `check`, `lint`, `fmt`, `spell`, `loc`, `env`, `schema` or `audit`                 |
| `args`        | More arguments for the `step`                                                                                        |
| `deps`        | Tasks that must pass first. `"^build"` is `build` in every package this one depends on, `"build#web"` is one package |
| `inputs`      | Globs of the files it reads. `!` in front leaves files out. With `workspaces` also in packages its manifest names    |
| `outputs`     | Globs of the files it writes                                                                                         |
| `cache`       | `false` never caches. `true` caches a `run` task without `inputs` by all files of its folder                         |
| `env`         | Variables to set                                                                                                     |
| `pass_env`    | Names of variables of your environment that belong to the cache key                                                  |
| `cwd`         | Folder to run in                                                                                                     |
| `workspaces`  | `true` runs it in every package but a root package.json, a list such as `["apps/*"]` in some                         |
| `setup`       | `true` for a task that prepares others, such as `npm ci`                                                             |
| `creates`     | Files a `setup` task makes. While they and its `inputs` are unchanged it does not run                                |
| `description` | Shown by `rasp tasks`                                                                                                |

A task with neither `run` nor `step` is a name for its `deps`.

## `[pipelines.<name>]`

| Key           | Meaning                                             |
| ------------- | --------------------------------------------------- |
| `tasks`       | The tasks to run. What they depend on comes along   |
| `parallel`    | The most tasks at once                              |
| `fail_fast`   | `false` runs every independent task after a failure |
| `description` | Shown by `rasp plan`                                |

## Examples

Install packages only when the lockfile changed:

```toml
[tasks.install]
run = "npm ci"
setup = true
inputs = ["package.json", "package-lock.json"]
creates = ["node_modules/.package-lock.json"]

[tasks.test]
run = "npm test"
deps = ["install"]
```

A built-in step with other arguments:

```toml
[tasks.changed]
step = "check"
args = ["--changed", "origin/main"]
```

## Reports

```sh
rasp run ci --report junit=reports/rasp.xml
rasp run ci --report markdown=reports/rasp.md
```

The formats are `junit`, `sarif`, `gitlab`, `json` and `markdown`.

## The cache

Results are in `.rasp/cache`, which must not be committed. `rasp cache stats` shows the size, `rasp cache clean` deletes everything, and `rasp run ci --no-cache` neither reads nor writes it. A failed run is never stored.
