# Battle test of everything besides formatting (BTX)

Work in progress. Base: `one-settings-file-and-more-rules`.

## Faults found and repaired

1. **Wrong "cached": variables.** A task stayed "cached" after a variable changed that its code reads in a common way: `const { API_URL } = process.env`, `"X" in process.env`, `import { env }`, `Bun.env`, `"X" in os.environ`, `os.environ.pop`, `ENV.has_key?`, `getenv()["X"]`, `${#X}`, `printenv X`, `ifdef X` and more. Of 144 ways to read a variable, 31 were right before.
2. **Wrong "cached": what the command calls.** With explicit `inputs`, a changed script, `Makefile`, `justfile` or `package.json` script that the command itself calls left the task "cached", although the documentation says that these files count. The same for a command that asks `git` about the history, such as `git describe`.
3. **`rasp config migrate`, Biome: other files than before.** `includes` with exceptions, narrowing lists, patterns for the top folder only, and `files` together with `linter` were moved to places that mean something else.
4. **`rasp config migrate`, Biome: overrides.** A later override that turns a rule on again, and options that only an override sets, were lost.
5. **`rasp config migrate`, Biome: parameters.** `no-unused-vars` was said to find what Biome finds, but did not look at parameters, or looked at more than Biome does.
6. **`rasp deadcode` after the move.** Plugins that `[lint.javascript]` loads were reported as unused packages.
7. **`rasp config migrate`, Flake8.** `max-line-length` became the width of the formatter without a word, also when E501 is off and nothing measures lines. One project went from 6 to 2133 lines that `rasp fmt` wanted to change.
8. **`rasp config migrate`, ESLint: a proof that proved less than it said.** "finds the same before and after" compared two forms of the converted rules, never ESLint.
9. **`rasp config migrate`: configs that nobody mentioned.** Nested `biome.json` files and the configs of markdownlint, cspell, codespell, jscpd, remark, Stylelint and textlint were passed over in silence.
10. **`rasp run`: a pipe or a device in the command.** `cat < pipe` waited for ever, and `head -c 9 /dev/zero` was read until the memory was full (4 GB in 4.5 seconds), because rasp read every file that a command names.
11. **`rasp config migrate`, flat ESLint config: no JavaScript file checked at all.** An entry with its own `ignores` excluded these files for the whole project. With neostandard, `rasp lint` then said "no problems" and read no `.js`, `.mjs`, `.cjs` or `.ts` file. With planted mistakes, @fastify/cors, avvio, fast-uri and sonic-boom went from 0 findings in common with ESLint to 114, 172, 143 and 87.
12. **`rasp config migrate`, flat ESLint config: a config that nothing can read.** Options that oxlint refuses (react/jsx-no-undef, react/no-unescaped-entities) were copied, so `rasp lint` stopped with an error after a move that said it went well.
13. **`rasp lint --fix`, Python: code that no longer passes.** lark failed 5 of its 1251 tests (copied parts between marker comments), wcwidth one (`import a.b as b` in a `try`), and mypy refused boltons, deepdiff, lark and responses (`F841`, `B009`, `B010`). These fixes need `--unsafe-fixes` now where the file has such a place.
14. **`rasp config migrate` a second time.** In ipython the second run set `line-length = 160` for `rasp fmt`, because the first had removed `[tool.black]`.
15. **`rasp config migrate`, Biome: new findings without a word.** Some rules of oxlint find more than the rule of Biome that they stand for. With Biome in `node_modules` rasp says so; without it, 1943 new findings in one project (halovfx/vfx) came without a word. They are named now.
16. **`no-redundant-use-strict`** called `"use strict"` needless in a CommonJS package, where it is not.

## Changed expectations

- `the_recommended_rules_of_biome_are_carried_over_without_being_written_down` expects `exclude = ["/dist"]` at the top of `[lint.javascript]` and no longer `exclude_files` in an override: the same files, written once.
- `tests/fixtures/docs/config-migrate/output.txt` and the switching guide show the new sentence of fault 8.
