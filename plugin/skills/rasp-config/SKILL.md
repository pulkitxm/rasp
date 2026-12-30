---
name: rasp-config
description: Write or change rasp.toml and .raspignore. Use when asked to configure rasp, turn a rasp rule on or off, change a limit, add a rule of the project's own, or leave files out of rasp. Not for making a finding go away that should be fixed.
---

# Configure rasp

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

rasp works without a config. Add a key only when a default does not fit.

## Find the right file

`rasp.toml` holds hooks, tasks, pipelines and the rules of `rasp check` and of the linters other than ruff and oxlint. The rest stays where its tool reads it:

- ruff rules: `ruff.toml`, or `[tool.ruff]` in `pyproject.toml`
- oxlint rules: `.oxlintrc.json`. rasp does not read ESLint configs
- formatting: the Prettier config, `biome.json` or `.editorconfig` the project has. `[fmt]` in `rasp.toml` wins over them
- spelling: `typos.toml`

## Write it

```sh
rasp rules
rasp explain max-lines
```

Copy only the keys you need:

```toml
preset = "recommended"

[files]
exclude = ["generated/**"]

[rules]
no-crlf = "error"
max-lines = { level = "warn", max = 600 }

[[overrides]]
files = ["scripts/**"]
rules = { debug-leftovers = "off" }

[[custom]]
id = "no-legacy-fetch"
pattern = 'legacyFetch\('
message = "use the client in src/api.ts"
files = ["src/**/*.ts"]
```

`preset = "strict"` turns every rule on: ask first. For a key that is not here, run `rasp schema` and look it up.

## Leave things out honestly

Take the narrowest of these, say why in a comment, and tell the user:

1. One line: a comment with `rasp-ignore debug-leftovers -- reason`.
2. One rule for some paths: an `[[overrides]]` entry.
3. Files nobody edits by hand, such as generated code or fixtures: `.raspignore`, in `.gitignore` syntax. `rasp lint` reads it for Python only, so list JavaScript and TypeScript files under `ignorePatterns` in `.oxlintrc.json` too.

Never turn a rule off for the whole project, raise a limit or leave out source files to get a green result. When a rule is wrong for the project, show the user the findings and let them decide.

## Check it

```sh
rasp schema validate rasp.toml
rasp check
```

- Exit `0`: the file is valid, and no rule reports an error.
- Exit `1`: `rasp schema validate` names the line with the wrong key, `rasp check` the findings.
- Exit `2`: `rasp.toml` cannot be used. The message names the key.

For the settings of `rasp fmt`, one config per package and turning a tool off, read [settings.md](references/settings.md).
