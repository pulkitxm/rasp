---
name: rasp-deadcode
description: Find and remove unused files, exports, dependencies and dead code in JavaScript, TypeScript, Python and Rust with rasp deadcode. Use when asked to clean up unused code or packages, or in place of knip, vulture, deptry or cargo-machete. Not for lint warnings about one unused variable.
---

# Unused code

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

Install the project's dependencies first, or rasp guesses which package a command belongs to.

## 1. Look

```sh
rasp deadcode
```

- Exit `0`: nothing unused, or only warnings.
- Exit `1`: something is unused.
- Exit `2`: a file, manifest or config could not be read, so the report is not complete and `--fix` removes nothing. Repair that first.

JavaScript settings are in `[deadcode]` in `rasp.toml`; without that table rasp reads the config of knip. It also reads the config of vulture, deptry and cargo-machete. `--lang js`, `--lang python` or `--lang rust` picks one language, `-W web` one package of a monorepo.

## 2. Check each finding before you delete

A static report cannot see everything. Search for the name first:

```sh
rasp grep -n -F parsePrice
```

It is in use when a framework loads it by its path or name, a config, a script, a template or a workflow names it, it is imported with a computed path, or it is the public API of a published package.

Many findings at once, such as every type test or all exports of `src/index.ts`, have one cause: a missing entry file. `package.json` often names built files that are not there yet. Add the sources to `entry` under `[deadcode]` in `rasp.toml`, or in the `knip.json` that is there, not to an ignore list. For Python, start with `rasp deadcode --lang python --min-confidence 80`.

## 3. Remove it

```sh
rasp deadcode --fix
```

This takes unused dependencies out of the manifest and `export` off what nothing imports. It deletes no file: `--allow-remove-files` does, so ask first. `--fix-type exports,types` limits it. Then delete by hand what is now dead, update the lockfile with the package manager, and run the build and the tests. Run `rasp deadcode` again, because one removal can uncover the next.

## 4. Keep it clean

```toml
[tasks.deadcode]
run = "rasp deadcode"
cache = false

[pipelines.ci]
tasks = ["check", "fmt", "lint", "deadcode"]
```

When there is too much for now, `rasp deadcode --max-issues 40` with today's number fails only when it grows. Never raise it.

## Do not hide findings

Do not ignore a folder or an issue type to get exit `0`. An entry in `ignore` or `ignoreDependencies` needs a reason, such as the framework that loads the file. Tell the user what you left and why.
