# The update from 0.1.9, 0.1.10 and 0.1.11 to 0.2.0, and its release notes

Work in progress. Branch `upgrade-to-0-2-0-5-done`, on `settings-with-all-reviews` (8274f3c7).

## What was wrong and what changed

1. **A wrong setting named no line, or the wrong file.** `rasp: invalid config` now names the file and the line, also for a `rasp.toml` further up, and no line when more than one place fits. Point 8 of the reader: with a wrong level in the `[[overrides]]` at the top and a right one in those of a package, the package was blamed. Now each file is also read alone, and the one that is refused is named. Commits "Name the file and the line of a wrong setting in rasp.toml" and "Blame the file that holds the wrong setting, also when two files have overrides".
2. **Notes that stand twice in a JSON file were errors** (47 wrong ones in `airbnb/javascript`). `_comment`, `__comment`, `$comment` and `//` may repeat. `comment` may only in a file whose name starts with a dot, so a locale file that loses a text by it is still reported (point 7). Commit "Let the keys that hold notes repeat in a JSON file".
3. **`no-comments` reported comments that other programs read**, and lost those in a `<style>` of an XML file. The exceptions are as narrow as the programs are (point 7): `//#if` only in JavaScript and TypeScript, `// ignore:` only in Dart, `#USAGE` only as usage reads it. Commits "Leave the comments that other programs read out of no-comments" and "Let "ignore:" pass no-comments only in Dart, and USAGE only as usage reads it".
4. **The skill files of 0.1.9 and 0.1.10 were taken for work of the user** by `rasp init --agents` and would have stayed old for good. Those of 0.1.11 are the same as those of 0.1.10. Commit "Bring the skill files of 0.1.9 and 0.1.10 up to date".
5. **Clippy refused six places of the base.** Commit "Follow clippy in the tree that this branch starts from", the same as on `steady-type-checks-5-done`. Nothing changes in what rasp does.
6. **`rasp config migrate` wrote a `ruff.toml` that `rasp fmt --check` refused** right after the move, and said "Migrated 1 config" when nothing had moved. Commit "Write a formatted ruff.toml when settings move, and count only what moved".
7. **`rasp fmt` rewrote `configure` scripts that Autoconf generates**, 8,509 lines in Tcl, and ShellCheck worked 213 seconds on that file. 0.1.10 left them alone, and so does this branch. Commit "Leave a configure script that Autoconf generated alone".
8. **The check for Windows failed** on a function that only Unix calls. Commit "Build a function only where it is used", the same as on `steady-type-checks-5-done`.
9. **`rasp fmt` broke a Makefile that starts with `#!/bin/bash`**: it was formatted as shell, the tab of every recipe went away, and `make` stopped with "missing separator". A Dockerfile with `#!/usr/bin/env python3` was read as Python (31 syntax errors in place of 5 findings of hadolint, in `GoogleCloudPlatform/kubernetes-engine-samples`). Found while comparing with 0.1.11, which left both alone. Commit "Leave a Dockerfile or Makefile alone whose first line names an interpreter".

## Checks

All on this branch in a container with Linux, 4 processors.

- **Each new test fails without its change.** The new tests were run against the program of the base (8274f3c7): 4 fail in `config_wrong_values`, 1 in `comments_of_other_languages`, 1 in `agents`, 1 in `native_rules`, 2 in `config_migrate`, 2 in `scripts_without_an_extension`. With the change all pass.
- **The tests of the area**: 451 of 451 (`deadcode`, `config_migrate`, `scripts_without_an_extension`, comparisons with knip, vulture, oxlint and ripgrep), and before that 123 of 123 in `config_wrong_values`, `agents`, `comments_of_other_languages`, `native_rules`, `docs_examples` and `docs_match`.
- **As a user that is not root**, 28 files: `honest_files` 34, `unreadable_configs` 14, `scoped_files` 6, `fmt_unchecked` 24, `terraform_unused_locals` 11, `kotlin_files` 4, `java_closed_files` 6, `proto_import_roots` 71, `hooks_migrate_meaning` 18, `fmt_python_search` 9, `unprepared_system` 6, `config_wrong_values` 8, `comments_of_other_languages` 15, `agents` 65, `native_rules` 24, `php_fix_keeps_meaning` 9, `ci_linters` 19, `ruby_built_in` 57, `hostile_trees` 4, `sql_dialects` 167, `deploy` 31, `audit` 14, `pipeline_inputs` 44, `pipeline_far` 17, `pipeline_far_folders` 10, `scripts_without_an_extension` 7, `config_migrate` 63, `daemon` 33: all passed.
- `watch` as that user: 94 of 94, 1 is left out on purpose.
- **The whole suite** is running in six parts: 2,119 of 2,137 in the first (18 missed the original tools, which were installed afterwards; those tests passed with the area), 2,137 of 2,137 in the second and in the third.
- **Instructions**, `scripts/bench.py count --limit 3`, base 8274f3c7 against bf5ae0f5: no command needs more than 0.6% more (`long line`; the limit is 3%). `run warm` and `plan` need 1.4% and 1.2% fewer. The program grew by 0.1%. Both were built with 16 codegen units in place of 1, because the machine had too little memory for 1.
- `cargo fmt --all --check` and clippy for `x86_64-pc-windows-msvc` (`scripts/clippy-elsewhere.py`, all targets, warnings are errors) are clean on bf5ae0f5.

## The release notes (draft)

### What's Changed

With rasp 0.2.0, one `rasp.toml` can hold what used to be spread over the configs of Prettier, Biome, ESLint, oxlint, typos, knip, depcheck, actionlint and swift-format. `rasp config migrate` moves these settings. Nobody has to move: a project that keeps its old configs is read as before.

No setting of 0.1.9, 0.1.10 or 0.1.11 went away and none changed its meaning. What does change for an existing project is the number of files that rasp reads and a few findings. They are listed below.

### What is new

**New tables in `rasp.toml`.** `[fmt]` now takes every option of Prettier except `plugins` and `checkIgnorePragma`, and `style = "biome"` formats as Biome does. `[lint.javascript]` holds the rules for JavaScript and TypeScript, `[lint.actions]` the checks of GitHub workflows, `[spell]` the spelling settings, `[deadcode]` the settings for unused code and `[fmt.swift]` those for Swift. `deny_warnings = true` under `[lint]` makes `rasp lint` fail on a warning.

**`rasp config migrate` moves the old configs there.** For everything that moves into `rasp.toml` it compares the findings before and after the move and prints the result, such as "`rasp fmt` finds the same before and after [fmt]: 206 findings". When they would differ, the old config stays in use. Every setting that it cannot move is named. Settings of Black, isort and Flake8 still go into the config of ruff. RuboCop, clang-format, rustfmt, SwiftLint, ShellCheck and hadolint keep their own files.

**More rules.** `rasp check` has 78 new rules for CSS, HTML and JSON, and `rasp lint` has 79 more rules for JavaScript and TypeScript that Biome has too. All but one are off until you turn them on. The one that is on is `json-duplicate-keys`.

**Scripts without an extension are read.** `rasp fmt`, `rasp lint` and `rasp check` know a script by its first line, such as `#!/bin/sh` or `#!/usr/bin/env python3`. This works for shell, Bats, Python, Ruby, Node, Deno and PHP. `gradlew`, `mvnw`, a `configure` that Autoconf generated, and files whose name says another language, such as a `Dockerfile` or a `Makefile`, are left alone.

**Errors in `rasp.toml` name the line.** ``rasp: invalid config /shop/rasp.toml:3: unknown rule `nope` in [rules]`` replaces a message that did not always name the file. When more than one place could be meant, the message names the file alone.

### What changes for an existing project

We ran 0.1.9, 0.1.10, 0.1.11 and 0.2.0 side by side on 128 public projects, and on 52 copies of them with a `rasp.toml`. In 96 of the 128 projects `rasp run` printed the same. Two of them had passed `rasp lint` or `rasp check` and now fail it, for one of the first two reasons below. All other files were formatted exactly as before: of 24,693 files that `rasp fmt` changed, only the 633 scripts without an extension were new.

**Scripts without an extension can bring new findings.** They can need formatting, and ShellCheck, ruff or mago can find something in them. Three things can happen that look odd at first:

- A script with `#!/bin/sh` that uses something only bash knows, such as `&>`, cannot be formatted. `rasp fmt --check` then ends with exit code 2 and names the line. Write `#!/bin/bash`, or leave the file out.
- A script that reads its own lines, or that is shell only at its start and then goes on in Tcl, Perl or Scala, cannot be formatted either. Here `rasp fmt --check` also ends with exit code 2. Leave such a file out.
- ShellCheck needs very long for a few scripts. In one of the projects a single file keeps it busy for 84 seconds, so the first `rasp lint` there takes a minute and a half instead of less than a second. The second run comes from the cache and took 0.05 seconds.

**A key that stands twice in one JSON object is an error.** Most programs keep only the last value and say nothing. Keys that hold notes may repeat: `"//"`, `"_comment"`, `"__comment"`, `"$comment"`, and `"comment"` in a file whose name starts with a dot.

**`no-comments` finds comments in more files.** This matters only when you turned the rule on, by itself or with `preset = "strict"`. It now reads the comments of Dart, Scala, R, Lua, Gradle, CMake, Protobuf, SVG, project files of .NET, Gemfiles and more, and those in the styles and scripts of a page. Text between the tags of JSX no longer counts as a comment, and neither does an HTML comment inside of a code example in Markdown. Set `examples = true` to find those in code examples.

**Swift projects see fewer and other warnings.** `rasp lint` no longer reports what `rasp fmt` writes, such as the comma at the end of a list. A project with a `.swift-format` now also sees the rules of swift-format that only report, as warnings.

**`rasp fmt` says what it leaves out.** It names the first file that a setting leaves out, and how many more there are.

### What to do

1. Update rasp everywhere at the same time: on your machines and in CI. rasp 0.1.11 and older refuse a `rasp.toml` with one of the new tables or keys and say which one they do not know.
2. Run `rasp fmt`, then `rasp lint` and `rasp check`, and look at the scripts that are read for the first time.
3. To leave a file out, name it in `rasp.toml`: `exclude = ["bin/old-script"]` under `[files]`. To turn the new JSON rule off, write `json-duplicate-keys = "off"` under `[rules]`.
4. To move your settings, run `rasp config migrate --dry-run`, read the changes, and then run it without `--dry-run`. With `--remove-sources` it also deletes each old config that was moved completely. It writes `rasp.toml` and the config of ruff in the form that `rasp fmt` gives them. As soon as one of the new tables exists, rasp no longer reads the old config for it, so do not write a table beside an old config by hand. Mostly a warning says so, such as `knip.json is no longer read, because rasp.toml has a [deadcode] table`. There is no warning yet for a `.swift-format` beside `[fmt.swift]` and for a `.prettierrc` beside `style = "biome"`.
5. When you set up your coding agent with `rasp init --agents`, run it again. It brings the skill files of 0.1.9 and 0.1.10 up to date and leaves files alone that you changed.

Nothing has to be done for the cache, the background process and the git hooks. The first run fills the cache anew. Hooks that an older rasp installed start the new program. An editor goes on with the old rasp until you restart its language server.

A result that an older rasp recorded with `rasp ci --record` is not used: `rasp ci verify` says that it is from rasp 0.1.10, and hosted CI runs by itself once.

`rasp deadcode` can name a plugin of Prettier or ESLint as unused once the old config that named it is gone. Nothing uses it then, so you can uninstall it.

`rasp config migrate` loads an `eslint.config.js` with Node, as before, so install the packages of the project first.

### Repairs

- `rasp fmt` deleted text that stood beside the values of a test table, such as a comment behind a row of `test.each`. Now the table stays as it is.
- A setting that is wrong in a `rasp.toml` further up is reported for that file, when it is clear which one it is.
- Comments that another program reads no longer count for `no-comments`: `/*rtl:ignore*/`, the `#MISE` and `#USAGE` lines of mise tasks, and the conditions of .NET templates and server-side includes.
- A task whose package names a folder outside of the workspace with `file:` was called cached after something in that folder had changed. It runs again now. A package that another package names by its path counts as one of its dependencies.
- `rasp lint --fix` never moves code behind a `//` comment and never writes a file that cannot be read afterwards. Such a fix is left out and the finding stays. `--fix-suggestions` and `--fix-dangerously` keep every comment.
- `import/no-duplicates` names a default import once. Three fixes for Python that broke a type check or a guarded import are held back.
- More scripts of Vue, Svelte and Astro files are linted, such as one whose tag goes over several lines. rasp also knows the names that the modules, handlers and attributes of a page use and declare. Both can change the findings.
- Formatters keep text that they lost before, or name the file and leave it as it is. This concerns Ruby, Go, PHP, CSS, Svelte, HTML, Markdown, Handlebars, YAML, Javadoc, TypeScript with broken words, and the style of Biome.
- `rasp config migrate` keeps the options of ESLint rules in overrides, keeps an `.eslintrc.json` and a `biome.json` that a folder below reads, leaves out exactly the files that Black leaves out, puts the old files back after Ctrl-C and changes nothing in a second run.
- `rasp hooks migrate --remove-sources` keeps each old config that lost a setting, and says how many.
- Several hook runs at once keep the edits that are not staged.
- `max_size` under `[fmt]` holds for every language, also for Python, notebooks, the editor and piped text.
- `-c=file` and `-cfile` are read as `--config file`. Paths such as `./*.js` and `!keep.ts` work in the `[fmt]` of a package.
- A `rasp.toml` that is there and cannot be read, such as a broken link, ends the run with exit code 2.
- Steps for lint, fmt and schemas run again when a file beside the project that they read changes. Cached tasks follow every folder that a manifest of pnpm, uv, Cargo, .NET, Gradle, CMake or Swift names.
- `--affected` finds packages behind symbolic links, and `rasp watch` gathers a large change into one run.
- `rasp schema validate` names the documents that it could not read.

### Speed

SPEED

## Sentences to add when another branch comes in

These changes are not on the branch that this one starts from, so the notes above do not have them. Each line names the branch and the text. The ones under "Can break a run" belong into "What changes for an existing project", the others into "What is new" or "Repairs".

Can break a run or change a file:

- `yaml-and-markdown-rules-2`: "`rasp lint` checks YAML files itself. A file that is not valid YAML and a key that stands twice are errors from the start. To turn them off, write `\"yaml/syntax\" = \"off\"` and `\"yaml/duplicate-keys\" = \"off\"` under `[rules]`, with the quotes. A file that is broken on purpose goes into `exclude` under `[lint.yaml]`."
- `strict-and-clean-2`: "`preset = \"strict\"` now also counts for `rasp lint`. The rules for JavaScript and TypeScript that Biome has on by default are errors then, so a project with strict will see new errors." And: "`secrets` reads tracked files also in output folders and behind .gitignore."
- `smaller-gaps-2`, `smaller-gaps-repaired-10`: "An unknown name of a ruff or oxlint rule in `rasp.toml` is an error, and a rule of oxlint that needs types ends the run when `type_aware = true` is missing." And for the strict preset: "`no-comments` reads `.gitignore`, `.env` files and the scripts in workflows, and `no-em-dash` reads lockfiles."
- `deploy-and-own-ci-5`: "Env files: `\\$`, single quotes and `${X:-d}` with an empty `X` are read as other tools read them. A project that relied on the old reading gets other values. `run = \"\"` in a deployment is refused."
- `agents-use-rasp-5-done`: "`workspaces = true` also runs the task in the package at the top. `rasp ci` no longer prints the diffs of Python files; `args = [\"--diff\"]` on the task brings them back. With `fix = true` in the config of ruff, `rasp ci`, the editor and `rasp lint --staged` no longer write files."
- `battle-format-0-2-0`: "Some CSS, SCSS, Less, GraphQL, JSON and Markdown files get another layout once, so `rasp fmt --check` can name them after the update. Run `rasp fmt` once. Swift: an earlier version took `public` away from a property in a `public extension` that has only `private(set)` or `internal(set)`. Look for such properties if you formatted Swift code with it."
- `links-and-php-2`: "`RASP_LYCHEE` and `RASP_MAGO` have no effect any more, rasp warns when one is set." And as new: "rasp checks links in Markdown and lints PHP itself, without a download."
- `audit-web-battle-5-done`: "A page that gets no score in a category fails `rasp audit web` now, also without a budget. Saved results are measured again once."
- `windows-and-signals-2`: "`rasp audit web --fix` saves a heavy PNG as lossless WebP and may delete the PNG. Every fix can be turned off under `[audit.web.static.rules]`." And as a repair: "Ctrl-C and a closed terminal end every task with all that it started, and Ctrl-Z stops all of it."
- `css-and-html-rules-check-5`, `js-rules-check-5`: the 78 and 79 new rules stay off, so only their numbers in "More rules" have to be counted again, and "`useStrictMode` can find more, because CommonJS files are read as scripts".
- `steady-type-checks-5-done`: "`rasp lint` names every type error of a Go package and of a C or C++ file, not only the first, and names the crates that a changed crate breaks. A cached type check runs again when a package, a variable of the compiler or a config outside of its folder changes. New findings may appear."

Changes nothing that worked:

- `own-translations-2`: "`rasp i18n generate` makes a small typed module for Next.js out of your locale files, and `rasp i18n migrate` moves a project from next-intl to it. It shows the changes first and writes with `--write`."
- `say-why-on-top-8`: "rasp says in one line under a task why it ran again, and `rasp plan` says it before. The first run after the update cannot say it. rasp writes one random key to `~/.local/state/rasp/last-runs.key`; it never leaves the machine."
- `own-commands-start-nothing-5`, `cached-behind-a-setup-task`: "A task made only of commands of rasp no longer runs again after an update of Chrome, CMake or another program that it does not start. A task behind a task with `setup = true` comes from the cache on a fresh machine too."
- `migrate-battle-5`: "`rasp config migrate` names every config at the top that it does not take over, and why, and one config that cannot be read no longer stops the others."
- `packages-battle-5`: "The `.rpm` and `.apk` files are signed." and the key that has to be imported, as that branch says it.
- `docs-for-0-2-0`: "Every rule has a page with a wrong and a right example."
- `new-projects-sweep`: "The link check no longer reports pages that a site builds from Markdown, and `rasp i18n check` knows strings that Android and Swift projects define outside of their catalogs."
- `open-points-of-the-review-8`, `fuzz-the-programs`, `fuzz-before-0-2-0`, `editors-battle-5`, `no-lost-words-*`, `review-*-1`: repairs. What their reports name is either in the list of repairs above or was never in a release.

At that merge two things need a hand: the list of released skill files in `src/agents/parts.rs` has to hold the hashes of both sides (`agents-use-rasp` and `docs-for-0-2-0` change `rasp/SKILL.md` and `rasp-setup/SKILL.md`, so the released ones, `a0d9c1b1...` and `448ee87f...`, have to be in it), and "5." under "What to do" stays true only then.
