---
name: rasp-env
description: Check .env files against a typed schema and JSON, YAML or TOML files against a JSON Schema with rasp env and rasp schema. Use when a task adds or renames an environment variable, when .env.example is out of date, when an app fails on a wrong setting, or when asked to validate config files.
---

# Environment and config files

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

## Environment files

```sh
rasp env check
```

- Exit `0`: no error. Without a schema, or after `found no .env file`, only syntax and `.env.example` were checked.
- Exit `1`: a value of the wrong type, a required variable that is not set, or broken syntax.
- Exit `2`: `rasp.toml` is wrong, or a file cannot be read.

rasp prints names and lines, never values. Do the same: do not print, copy or commit a value from a `.env` file, and never write a real secret to `.env.example`.

Describe each variable in `rasp.toml`. Take the names from the code that reads them:

```toml
[env.vars.DATABASE_URL]
type = "url"
required = true
secret = true

[env.vars.PORT]
type = "int"
min = 1
max = 65535
default = 3000

[env.vars.LOG_LEVEL]
type = "enum"
values = ["debug", "info", "warn", "error"]
```

The types are `string`, `int`, `float`, `bool`, `url`, `email`, `enum`, `regex` and `json`. `env-unknown` names a variable you have not described yet. When you add one to the code, add it here and to `.env.example`. Ask the user for a value you do not know. In a deploy job, `rasp env check --process` checks the variables that the job gets.

## Config files

```sh
rasp schema validate
```

It checks JSON, YAML and TOML files that name a schema, and every `rasp.toml`. Exit `1` means that a file breaks its schema, with the line and the key. `schema-load` is different: the schema could not be downloaded or read, so the file was not checked. Exit `2` means a path that does not exist or a wrong setting.

Give files that name no schema one:

```toml
[[schema.mappings]]
files = ["deploy/*.yaml"]
schema = "schemas/service.json"
```

For schemas inside the file, a shape without a JSON Schema and the public catalog for `package.json` and workflows, read [schemas.md](references/schemas.md).

## Repair the file, not the schema

When a value breaks the schema, find out which of the two is right. Do not loosen a type, make a variable optional or set `allow_extra` to get exit `0`. Change the schema only when the code accepts the value, and say so.

## Keep it checked

```toml
[pipelines.ci]
tasks = ["check", "fmt", "lint", "env", "schema"]
```
