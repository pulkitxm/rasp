# More settings

## Formatting

The options of Prettier, in snake case. `style = "biome"` formats as Biome does. `rasp config migrate` moves the config of Prettier or Biome here:

```toml
[fmt]
print_width = 100
single_quote = true
off = ["ktlint"]

[[fmt.overrides]]
files = ["docs/**"]
options = { prose_wrap = "always" }
```

`off` leaves the languages of these formatters as they are.

## Turn a tool of `rasp lint` off, or one of its rules

Ids are the ones `rasp lint` prints. Quote an id with a slash:

```toml
[rules]
"shellcheck/SC2086" = "off"
hadolint = "off"
```

Of ruff and oxlint this sets one rule at a time, such as `"ruff/F401"`. Groups and options go into `[lint.python]` and `[lint.javascript]`.

## Files a fix may not touch

rasp never rewrites snapshots, SQL migrations and other files whose bytes count. It names them and exits `1`. When the user wants one kind changed all the same:

```toml
[fix]
include = ["snapshots"]
```

## Vendored code

Folders such as `vendor` and `third_party`, build output and everything git ignores are skipped already. Do not list them. To check vendored code too:

```toml
[files]
vendored = true
```

## One config per package

A `rasp.toml` in a folder adds to the ones above it, and the nearest one wins key by key. With `root = true` it inherits nothing. Rules and formatting follow each file. Hooks, tasks and pipelines come from the `rasp.toml` nearest the folder you run in.

## Fail on what was not checked

```toml
[check]
strict = true

[lint]
strict = true

[fmt]
strict = true
```

A file that should have been checked and was not then ends the run with exit code `2`.

## Completion in the editor

The first line of `rasp.toml` can name the schema:

```toml
#:schema https://raw.githubusercontent.com/pulkitxm/rasp/main/schema/rasp.schema.json
```
