---
name: rasp-config
description: Write or change rasp.toml and .raspignore. Use when asked to configure rasp, turn a rasp rule on or off, change a limit, add a rule of the project's own, or leave files out of rasp. Not for making a finding go away that should be fixed.
---

# Configure rasp

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. Update it when it lacks a command below.

rasp works without a config. Add a key only where a default does not fit.

## Everything goes in rasp.toml

One `rasp.toml` configures the whole project:

- rules of `rasp check`: `[rules]`, `[[overrides]]` and `[[custom]]`
- formatting: `[fmt]`
- JavaScript and TypeScript rules: `[lint.javascript]`
- Python rules: `[lint.python]`
- GitHub workflows: `[lint.actions]`
- spelling: `[spell]`
- unused code: `[deadcode]`
- hooks, tasks and pipelines: `[hooks]`, `[tasks]` and `[pipelines]`

`rasp config migrate` moves a config of Prettier, Biome, ESLint, oxlint, typos, actionlint or knip and proves the result, and moves one of yamllint or markdownlint. Write no table next to such a config: the table wins.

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

[fmt]
print_width = 100

[lint.javascript.rules]
eqeqeq = "error"

[spell]
words = ["mosaique"]

[[overrides]]
files = ["scripts/**"]
rules = { debug-leftovers = "off" }

[[custom]]
id = "no-legacy-fetch"
pattern = 'legacyFetch\('
message = "use the client in src/api.ts"
files = ["src/**/*.ts"]
```

`preset = "strict"` turns on every rule that reads all files, and the rules for CSS, HTML and scripts that Biome has on by default: ask first. `rasp schema` lists every key.

## Leave things out honestly

Take the narrowest, say why in a comment, and tell the user:

1. One line: a comment with `rasp-ignore debug-leftovers -- reason`.
2. One rule for some paths: an `[[overrides]]` entry.
3. Files nobody edits by hand, such as generated code or fixtures: `.raspignore`, in `.gitignore` syntax.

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
