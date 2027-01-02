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

## Changed expectations

- `the_recommended_rules_of_biome_are_carried_over_without_being_written_down` expects `exclude = ["/dist"]` at the top of `[lint.javascript]` and no longer `exclude_files` in an override: the same files, written once.
- `tests/fixtures/docs/config-migrate/output.txt` and the switching guide show the new sentence of fault 8.
