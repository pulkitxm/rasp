# Battle test of everything besides formatting (BTX)

Base: `one-settings-file-and-more-rules` at 5a9b02bf. Measured on 2 January 2027.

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
15. **`rasp config migrate`, Biome: new findings without a word.** Some rules of oxlint find more than the rule of Biome that they stand for. With Biome in `node_modules` rasp says so; without it, 1943 new findings in one project (halovfx/vfx) came without a word. The rules and the number of their files are named now.
16. **`biome/no-redundant-use-strict`** called `"use strict"` needless in a package with `"type": "commonjs"`, where it is not. Biome is silent there.
17. **`rasp config migrate`, Biome: rules that are on and read nothing.** `noUselessThisAlias`, `noTsIgnore` and `noTripleSlashReference` became rules of oxlint that skip every JavaScript file, `useGetterReturn` one that skips every TypeScript file, and `noShadowRestrictedNames` one that knows five names and not the other builtins (259 of 259 findings missed in the measured projects). A clean project got "finds the same" and lost the rule. They are named now with the reason, and `biome.json` stays when it asks for one of them by name.

18. **Wrong "cached": two more ways to ask git.** `git -C "$(git rev-parse --show-toplevel)" describe` was cut at its brackets, and a second edit of a changed file did not count for `git diff` (found by the reader of this branch, both proven with the built program).
19. **`rasp config migrate`, Biome: an override outside of `linter.includes`.** With a list of files or a sorting of imports beside it, an override for `**/*.test.ts` also reached folders that Biome's linter does not read (same reader, proven against Biome).
20. **`rasp config migrate`, flat ESLint config: a function in `ignores` and a pair of globs in `files`** were dropped without a word, and the second kept everything from moving into `rasp.toml` (same reader, proven with the real converter).

In the evaluation itself: `eval/fix_effects/checks.py` counted a moved line number inside of a message of mypy as a new type error (tabulate). It no longer does.

## Changed expectations

- `the_recommended_rules_of_biome_are_carried_over_without_being_written_down` expects `exclude = ["/dist"]` at the top of `[lint.javascript]` and no longer `exclude_files` in an override: the same files, written once.
- `tests/fixtures/docs/config-migrate/output.txt` and the switching guide show the new sentence of fault 8.

## Decided

- What ruff calls unsafe stays available with `--unsafe-fixes`. Existing tests ask for it, and the name says what it is.
- A rule of Biome that rasp knows only in a wider form stays imported, and the new findings are named. Leaving it out would lose findings and keep `biome.json` in almost every project.
- A file that a command reads through a pipe or a device is no input of the cache.

## Left as it is, and worth knowing

- **`--unsafe-fixes` breaks something in 12 of 137 projects**, all of them Python: arrow, asgiref, boltons, deepdiff, lark, markdown, parso, responses, tinydb, toolz, tornado and wcwidth. `ruff check --fix --unsafe-fixes` breaks the same 12 projects, and changes as many files in 11 of them (parso: rasp 41, ruff 59). The rules behind the largest: SIM401 (`.get` on a class without it, markdown), PLC0414 and then F401 (a name that is exported again, boltons), PYI034 (asgiref), F401 for names that only a string uses (lark).
- **tornado**: `rasp lint --fix` changes the text of its own API, which a test compares with a stored copy. No code breaks.
- **The cache does not see** what its page names as limits: files outside of explicit `inputs`, ignored files that no command names, a program that only an input file starts, the content of `node_modules` or of a venv without a lockfile, and a `.env` that code reads itself. 102 of 144 ways to read a variable start the task again. The other 42 are names that are put together while the program runs, or variables that only a tool reads, such as `NODE_EXTRA_CA_CERTS`.
- **`LD_PRELOAD` and `LD_LIBRARY_PATH` do not count for every task**, only where a file or `pass_env` names them, as before this branch. Counting them is a little safer, but valgrind sets both, so the benchmark `run warm` measured tasks that run again (100.7% more instructions) and the limit of 3% would fail. In daily use the difference was 0.3%. The benchmark is unchanged. Whoever wants the two to count for every task has to warm up that benchmark under valgrind too; that is a decision for the owner.
- **ESLint leaves `.ts` files alone** when no entry of a flat config names them. rasp reads them always (sonic-boom).
- **Not found after a move from ESLint**: style rules such as `semi` and `quotes`, `no-undef`, `no-unreachable-loop`. Each is named by the command.
- A few more rules of Biome find places that the oxlint rule of the same meaning does not, such as `noInvalidUseBeforeDeclaration`, `useAriaPropsSupportedByRole`, `noGlobalAssign` for names of the browser, and `noPrecisionLoss` for decimals. `tests/fixtures/biome-examples/missed.txt` lists the known ones. With Biome in `node_modules`, the command names each finding that gets lost. Without it, it says that nothing is proven.
- **The same hole after ESLint**: `@typescript-eslint/no-this-alias`, `ban-ts-comment` and `triple-slash-reference` do not read JavaScript files in oxlint either. The command says that it does not compare with ESLint, and does not name these rules.

## Measured

**1. Fixes on 137 public projects** (117 of them with tests that ran; `site/src/data/fix-effects.json`, before in brackets: the published run with 0.1.7):

| step                                     | projects | rasp: type checks or builds that broke | rasp: test runs that broke | replaced tool    | its breaks |
| ---------------------------------------- | -------- | -------------------------------------- | -------------------------- | ---------------- | ---------- |
| `lint --fix`, Python                     | 56       | 0 (5)                                  | 1 (3)                      | ruff 0.17.7      | 5 and 5    |
| `lint --fix`, JavaScript                 | 44       | 0 (0)                                  | 0 (0)                      | oxlint 1.98.0    | 0 and 1    |
| `lint --fix`, Ruby and Rust              | 23       | 0 (0)                                  | 0 (0)                      | RuboCop, Clippy  | 0 and 1    |
| `lint --fix` with every rule, Python     | 56       | 3 (10)                                 | 11 (13)                    | ruff             | 8 and 15   |
| `lint --fix` with every rule, JavaScript | 44       | 0 (0)                                  | 2 (2)                      | oxlint           | 17 and 18  |
| `check --fix`                            | 137      | 0 (0)                                  | 0 (0)                      | pre-commit-hooks | 0 and 15   |
| `spell --fix`                            | 137      | 0 (0)                                  | 0 (0)                      | typos            | 7 and 55   |
| `deadcode --fix`                         | 44       | 0 (0)                                  | 0 (0)                      | knip             | 5 and 8    |

The one test run is tornado, which compares a stored copy of the text of its own API. The two of JavaScript with every rule compare the text of a function (fastify) and the word `'utf-8'` that a mock gets (lazy-mcp).

**2. Findings against the replaced tool** in the same run:

| tool               | findings of both | only the tool                       | only rasp                            |
| ------------------ | ---------------- | ----------------------------------- | ------------------------------------ |
| ruff               | 8337             | 0                                   | 88, in scripts without an extension  |
| ruff, every rule   | 350775           | 0                                   | 277, the same scripts                |
| oxlint             | 4539             | 1                                   | 1                                    |
| oxlint, every rule | 309619           | 11                                  | 293, in scripts without an extension |
| RuboCop            | 11951            | 0                                   | 0                                    |
| typos              | 8906             | 3437, in generated and copied files | 0                                    |
| knip               | 1014             | 482                                 | 32                                   |

The 482 findings that only knip has are mostly files (164), exports (128) and types (106). Looked at in minimist, ajv, fastify and superagent: knip calls the tests of minimist unused, and sources of ajv and superagent whose `package.json` names a build that is not there. The other projects were not looked at one by one.

**Times** without a cache, median of 5 to 7 runs, 4 cores, the release build without link-time optimization:

| command                                          | projects                                              | rasp         | the tool                                                                |
| ------------------------------------------------ | ----------------------------------------------------- | ------------ | ----------------------------------------------------------------------- |
| `lint`, the same Python files                    | boltons, tornado, babel, lark, jinja2, markdown       | 25 to 60 ms  | ruff 22 to 62 ms                                                        |
| `lint`, the same JavaScript and TypeScript files | fastify, pino, ajv, superagent, commander, handlebars | 16 to 51 ms  | oxlint 53 to 79 ms, its start through Node included                     |
| `lint`, the whole project                        | the same 12                                           | 79 to 285 ms | 21 to 82 ms; rasp also reads workflows, shell, Markdown, links and more |
| `spell`                                          | 6                                                     | 27 to 46 ms  | typos 28 to 58 ms                                                       |
| `deadcode --lang js`                             | 5                                                     | 25 to 58 ms  | knip 383 to 665 ms                                                      |
| `audit web`, one page                            | 2                                                     | 8.0 to 8.5 s | Lighthouse 6.1 to 7.1 s                                                 |

On both pages of the audit the scores for accessibility, performance and SEO are the same as from Lighthouse 13.9.1. Best practices differ in one audit (`charset`), because the server of rasp names the charset.

**Config moves** (`rasp config migrate` on 118 public projects, with `fmt`, `lint`, `spell`, `deadcode` and `check` before and after):

- 94 of the 118 move. The other 24 end with exit 2, because their ESLint config loads a package that is not installed; the message says so, and no file changes.
- A dry run writes nothing, and a second run never changes a file again.
- In 55 projects a command finds something else afterwards: the formatter in 40 and the linter in 37 (a deleted `.prettierrc` that is no longer formatted, rules that oxlint does not have, rules that find more). The command names the reason in each kind that was looked at; faults 3 to 9, 11, 12, 14, 15, 17, 19 and 20 come from the ones where it did not.

**3. Against the cache** (`eval/local_ci.py`, 137 public projects, `site/src/data/local-ci.json`; published before: 92 projects):

- All 307 tasks end with the exit code that they have without rasp, 145 of them failing ones.
- 1026 planted changes could be judged: a source, a config, a lockfile, a file outside of the package, a variable, a setting, another version of the tool, a file that the task writes itself, a killed run, two runs at once, a process left behind. None gives a wrong or a hidden result. 30 more belong to 5 projects whose task is never cached.
- 290 tasks print the same. In the other 17 the lines differ by times, by order or by a time limit on the busy machine.
- `rasp ci import` reads the CI of 72 of 75 projects, and all 147 imported tasks that ran end as they do without rasp.

**4. Speed.** `scripts/bench.py count` against the base found two things that no test shows: `rasp lint` parsed every Python file with a finding once more (30.7% more instructions in a Python project, repaired), and `LD_PRELOAD` and `LD_LIBRARY_PATH` in the cache key (see above, taken out again). With both repaired, the unchanged benchmark passes: every command is between 0.3% less and 0.6% more than the base (`python lint cold` +0.6%, `run warm` +0.4%), the limit is 3%.

## Checks

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `cargo check --all-targets --target x86_64-pc-windows-msvc` (with a stand-in for the C compiler of Windows) pass on the last commit that changes code. The tests themselves did not run on macOS or Windows.
- The 1697 unit tests, the test files that this branch touches, the 19 that read the files of the site, and every other crate ran on that commit too. The site builds with this program as in CI. The remaining files in `tests/` ran before the two speed repairs, which change one file of the Python fixes and one list of variables.
- `cargo test --workspace --no-fail-fast`: every test program of the workspace ran. The only failures are tests that compare with another version of a tool than this container has (vulture missing, Prettier 3.10.2, ripgrep 14). Each passes with the right version (vulture 2.16, Prettier 3.10.3, ripgrep 16.0.0), except for two of `oxlint_parity` that compare the help text: the npm package of oxlint starts through Node and leaves out the name of the program. The branch does not touch that text.
- With the program after the speed repair, `rasp lint --fix` leaves the same files as in the measurement above in 7 projects with and without every rule (boltons, click, deepdiff, jinja2, lark, responses, wcwidth).
- The 45 test files that take a permission away, `tests/honest_files.rs` (30 tests) among them, pass as a user that is not root.
- The hooks and MCP probes give the same as before the changes.

## Still open

- Whether `LD_PRELOAD` and `LD_LIBRARY_PATH` should count for every task (see "Left as it is").
- Whether this work moves onto `wip-settings-with-all-reviews` (see below).
- Nobody has seen this branch on macOS or Windows yet.
- `wip-battle-fixes-0-2-0` is still there: GitHub refused its deletion from this session with 403. Everything in it is in this branch, so it can go.

## The reader of this branch (READ-FIRST.md, in commit 3a935eb9)

- Points 4, 5, 6 and 7 are proven and repaired: faults 18 to 20.
- Point 3 is no fault: `@oxlint/migrate` 1.98.0 loads the config with the same plain `import()` as the wrapper, a `eslint.config.ts` with types moves with the real converter, and `rasp-scope:` survives it. The numbers of fault 11 come from the real converter too.
- **For the coordinator to decide:** the file also asks to move this work onto `wip-settings-with-all-reviews`. The brief of this session names `one-settings-file-and-more-rules` as the base, so the branch stays on that one. The table of overlaps in READ-FIRST.md says which side to take where both changed the same place.

READY d11aaa74446df4d96a5f46e4bea3404c27fd0ad8
