## What's Changed

With rasp 0.2.0, one `rasp.toml` can hold what used to be spread over the configs of Prettier, Biome, ESLint, oxlint, typos, knip, depcheck, actionlint and swift-format. `rasp config migrate` moves these settings. Nobody has to move: a project that keeps its old configs is read as before.

No setting of 0.1.10 went away and none changed its meaning. What does change for an existing project is the number of files that rasp reads and a few findings. They are listed below.

## What is new

**New tables in `rasp.toml`.** `[fmt]` now takes every option of Prettier, and `style = "biome"` formats as Biome does. `[lint.javascript]` holds the rules for JavaScript and TypeScript, `[lint.actions]` the checks of GitHub workflows, `[spell]` the spelling settings, `[deadcode]` the settings for unused code and `[fmt.swift]` those for Swift. `deny_warnings = true` under `[lint]` makes `rasp lint` fail on a warning.

**`rasp config migrate` moves the old configs there.** For everything that moves into `rasp.toml` it compares the findings before and after the move and prints the result, such as "`rasp fmt` finds the same before and after [fmt]: 206 findings". When they would differ, the old config stays in use. Every setting that it cannot move is named. Settings of Black, isort and Flake8 still go into the config of ruff. RuboCop, clang-format, rustfmt, SwiftLint, ShellCheck and hadolint keep their own files.

**More rules.** `rasp check` has 78 new rules for CSS, HTML and JSON, and `rasp lint` has 79 more rules for JavaScript and TypeScript that Biome has too. All but one are off until you turn them on. The one that is on is `json-duplicate-keys`.

**Scripts without an extension are read.** `rasp fmt`, `rasp lint` and `rasp check` know a script by its first line, such as `#!/bin/sh` or `#!/usr/bin/env python3`. This works for shell, Bats, Python, Ruby, Node and PHP.

**Errors in `rasp.toml` name the line.** `rasp: invalid config /shop/rasp.toml:3: unknown rule` replaces a message that did not always name the file.

## What changes for an existing project

We ran 0.1.10 and 0.2.0 side by side on 208 public projects. In more than 160 of them `rasp run` printed the same. Three projects that had passed a command now fail it, for one of the first two reasons below.

**Scripts without an extension can bring new findings.** They can need formatting, and ShellCheck, ruff or mago can find something in them. Two things can happen that look odd at first:

- A script with `#!/bin/sh` that uses something only bash knows, such as `&>`, cannot be formatted. `rasp fmt --check` then ends with exit code 2 and names the line. Write `#!/bin/bash`, or leave the file out.
- ShellCheck needs very long for a few scripts. In one of the 208 projects a single file keeps it busy for 84 seconds, so the first `rasp lint` there takes a minute and a half instead of less than a second. The second run comes from the cache and took 0.05 seconds.

**A key that stands twice in one JSON object is an error.** Most programs keep only the last value and say nothing. Keys that hold notes may repeat: `"//"`, `"_comment"`, `"__comment"`, `"$comment"`, and `"comment"` in a file whose name starts with a dot.

**`no-comments` finds comments in more files.** This matters only when you turned the rule on. It now reads the comments of Dart, Scala, R, Lua, Gradle, CMake, Protobuf, SVG, project files of .NET, Gemfiles and more, and those in the styles and scripts of a page. Text between the tags of JSX no longer counts as a comment, and neither does an HTML comment inside of a code example in Markdown. Set `examples = true` to find those in code examples.

**Swift projects see fewer and other warnings.** `rasp lint` no longer reports what `rasp fmt` writes, such as the comma at the end of a list. A project with a `.swift-format` now also sees the rules of swift-format that only report, as warnings.

**`rasp fmt` says what it leaves out.** It names the first file that a setting leaves out, and how many more there are.

## What to do

1. Update rasp everywhere at the same time: on your machines and in CI. rasp 0.1.10 refuses a `rasp.toml` with one of the new tables.
2. Run `rasp fmt`, then `rasp lint` and `rasp check`, and look at the scripts that are read for the first time.
3. To leave a file out, name it in `rasp.toml`: `exclude = ["bin/old-script"]` under `[files]`. To turn the new JSON rule off, write `json-duplicate-keys = "off"` under `[rules]`.
4. To move your settings, run `rasp config migrate --dry-run`, read the changes, and then run it without `--dry-run`. With `--remove-sources` it also deletes each old config that was moved completely. As soon as one of the new tables exists, rasp no longer reads the old config for it and says so, so do not write a table beside an old config by hand.
5. When you set up your coding agent with `rasp init --agents`, run it again. It brings the skill files of 0.1.9 and 0.1.10 up to date and leaves files alone that you changed.

Nothing has to be done for the cache, the background process and the git hooks. The first run fills the cache anew. Hooks that 0.1.10 installed start the new program.

`rasp config migrate` loads an `eslint.config.js` with Node, as before, so install the packages of the project first.

## Repairs

- `rasp fmt` deleted text that stood beside the values of a test table, such as a comment behind a row of `test.each`. Now the table stays as it is.
- A setting that is wrong in a `rasp.toml` further up is reported for that file, when it is clear which one it is.
- Comments that another program reads no longer count for `no-comments`: `/*rtl:ignore*/`, the `#MISE` and `#USAGE` lines of mise tasks, and the conditions of .NET templates and server-side includes.
- `no-comments` no longer misses comments inside of a `<style>` element of an XML file, such as `styles.xml` of an Android app.
- A package that another package names by its path counts as one of its dependencies, and a task that names a package below it runs again only when something in that package changed.

## Speed

SPEED
