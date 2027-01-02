# What moves from each tool, and what does not

| Old tool                                       | rasp command                      | What rasp does with its config                        | What stays behind                                                           |
| ---------------------------------------------- | --------------------------------- | ----------------------------------------------------- | --------------------------------------------------------------------------- |
| Prettier                                       | `rasp fmt`                        | `rasp config migrate` writes `[fmt]`                  | Plugins, except those rasp has built in. rasp warns for each one it ignores |
| Biome formatter                                | `rasp fmt`                        | `rasp config migrate` writes `[fmt]`                  | Nothing                                                                     |
| Biome linter                                   | `rasp lint`                       | `rasp config migrate` writes `[lint.javascript]`      | Rules with no equal in rasp, each named: see below                          |
| ESLint                                         | `rasp lint`                       | `rasp config migrate` writes `[lint.javascript]`      | Rules and plugins that oxlint does not have                                 |
| ruff                                           | `rasp fmt`, `rasp lint`           | Reads it as it is                                     | Nothing                                                                     |
| Black                                          | `rasp fmt`                        | `rasp config migrate` writes ruff's config            | Exclude patterns that are real regular expressions                          |
| isort                                          | `rasp lint --fix --select I`      | `rasp config migrate` writes ruff's config            | Profiles other than `black`                                                 |
| Flake8                                         | `rasp lint`                       | `rasp config migrate` writes ruff's config            | Plugin codes ruff does not have                                             |
| lychee                                         | `rasp lint`, `rasp lint --online` | Reads it, `rasp config migrate` writes `[lint.links]` | Links outside of Markdown. `exclude` and others stay in its file            |
| mago                                           | `rasp fmt`, `rasp lint`           | Reads it as it is                                     | `mago analyze` and `mago guard`                                             |
| husky, lint-staged, lefthook, simple-git-hooks | `rasp hooks`                      | `rasp hooks migrate` writes `[hooks]` in `rasp.toml`  | Nothing: unknown commands are kept as they are                              |
| pre-commit                                     | `rasp hooks`                      | `rasp hooks migrate` writes `[hooks]` in `rasp.toml`  | Hooks from other repositories, which still run through `pre-commit run`     |

## Biome lint rules

`rasp config migrate` writes every rule that `biome.json` turns on, also the recommended ones, to `[lint.javascript]` in `rasp.toml` when rasp has the same rule: `noDebugger` becomes `no-debugger`. Rules for CSS, HTML and JSON go to `[rules]`. It names each rule that has no counterpart. When Biome is installed, it also compares what both find and names each difference. Show the user that list, and keep Biome for those rules until the user decides.

## A rule or plugin that rasp does not have

Keep the old linter for that rule alone, and run it in the pipeline next to rasp:

```toml
[tasks.eslint]
run = "npx eslint src"
inputs = ["src/**", "eslint.config.js", "package.json"]

[pipelines.ci]
tasks = ["check", "fmt", "lint", "eslint"]
```

## A Prettier plugin that rasp ignores

Leave the files it formats out of `rasp fmt` with an entry in `.raspignore`, keep Prettier for these files as a task, and tell the user.

## Different output

- `rasp fmt --diff` prints what rasp would change. On a commit where the old formatter passes, each hunk is a difference to explain.
- When files that the old tool skipped show up, move its ignore list: `.prettierignore` is read by `rasp fmt`, so look at the `exclude` keys of the other tools first.
- `rasp lint` finds more than the old linter when the old one had rules turned off. Turn off the same rules in the linter's own config, one by one, and say which. Do not turn off others.

## Go back

`rasp hooks uninstall` removes the hook scripts of rasp and puts back what `--force` moved away. Everything else is in git.
