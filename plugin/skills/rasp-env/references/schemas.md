# Schemas for config files

rasp takes the first of these that fits a file: `--schema` on the command line, a mapping or rule in `rasp.toml`, a schema named in the file, the public catalog.

## Named in the file

- JSON: a `$schema` key at the top
- YAML: the comment `# yaml-language-server: $schema=../schemas/service.json`
- TOML: the comment `#:schema ../schemas/service.json`

A path starts at the folder of the file. Editors read the same lines.

## A shape without a JSON Schema

```toml
[[schema.rules]]
name = "app config"
files = "config/app.yaml"
strict = true

[schema.rules.shape]
name = "string"
region = "string?"
tags = "string[]"
replicas = { type = "int", min = 1, max = 10 }
mode = { type = "enum", values = ["blue", "green"] }
```

A `?` makes a key optional. With `strict = true` a key that is not listed is an error.

## The public catalog

```toml
[schema]
catalog = true
```

This checks well-known files such as `package.json`, `tsconfig.json` and GitHub workflows. It downloads the schemas once. `rasp schema validate --offline` uses only what is there already.

## Values in messages

Values are printed as `***`. `--show-values` prints them, except for keys that look like secrets. Do not use it on files that hold secrets.

## A schema for .env files next to them

`.env.schema` in the project root does the same as `[env.vars]` in `rasp.toml`, with comments above each variable:

```dotenv
# @type=url @required @secret
DATABASE_URL=
# @type=int(min=1,max=65535)
PORT=3000
```
