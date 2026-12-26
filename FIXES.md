# Lint of JavaScript and TypeScript (JSL)

100 public projects (24 with an oxlint configuration, 56 with one of ESLint, 20 with none), compared with oxlint 1.98.0: the official program for repairs, the npm package for findings.

- **Findings**: no difference on the 88 projects whose configuration oxlint could load, apart from the four that are explained under "Known differences".
- **Repairs**: with their own configurations `oxlint --fix`, and rasp before, broke 5 files (rollup 2, webpack 3) and deleted 33 comments in 7 projects. rasp now breaks none; 2 comments differ, both in cheerio, where a jsdoc rule rewords them. With every rule on it broke 12 files, now none.
- **Tests of the projects**: 34 suites ran before and after `rasp lint --fix`. All give the same result.
- 17 commits with repairs, each with a test that fails without it.

"Broken" means that a file which parsed before the repair does not parse after it.

## Faults and fixes

Rows 1 to 14 are repairs that oxlint 1.98.0 makes as well. rasp keeps the finding and leaves the code alone, or writes it correctly. No option was added and no rule lost its place in `--rules`.

| # | Command | Before | Now |
| --- | --- | --- | --- |
| 1 | `lint --fix`, `unicorn/no-useless-spread` | `[...x.slice(1)]` became `x.slice(1)`, also for a string; `[...await x].length` became `await x.length`; `f(...[], x)` became `f(, x)`; objects with accessors were inlined | copies go only where the value is always new; parentheses are written |
| 2 | `unicorn/no-unnecessary-await` | `await 0;` became `0;`, so later code ran too early | only `await await x` is repaired |
| 3 | `unicorn/no-single-promise-in-promise-methods` | `await Promise.all([a ? b : c])` became `await a ? b : c` | parentheses |
| 4 | `unicorn/require-module-specifiers` | the only `export {}` was removed, so the file was no module any more | stays |
| 5 | `unicorn/prefer-at` | `x[x.length - 1]! += 1` was reported, and written as an assignment to `at(-1)` | no finding |
| 6 | `unicorn/prefer-class-fields` | `declare a: number;` got a value: a syntax error | no repair |
| 7 | `unicorn/prefer-string-raw` | templates in import attributes, module names, keys: a syntax error | no repair |
| 8 | `eslint/no-var` | `for (let i = 1 in x)`: a syntax error | no repair |
| 9 | `unicorn/text-encoding-identifier-case` | `charset === 'utf-8'` became `'utf8'` (55 tests of express and 116 of body-parser failed); `<p>UTF-8</p>` became `<p>Uutf88</p>` | only where the string is an encoding |
| 10 | `unicorn/prefer-query-selector` | `getElementById('a.b')` became `querySelector('#a.b')`: another element | only for a plain name |
| 11 | `unicorn/prefer-single-call` | `router.push(a); router.push(b);` became one call | only on a variable that starts as an array |
| 12 | `unicorn/prefer-dom-node-dataset`, `unicorn/prefer-dom-node-text-content` | `null` became `undefined`; `innerText` became `textContent`, which has hidden text too | no repair |
| 13 | `vitest/prefer-expect-resolves` | `expect(await x, 'reason')` lost the reason | no repair |
| 14 | every safe repair | comments inside the replaced code were deleted | such a repair is left out |
| 15 | `lint` with `oxlint-suppressions.json` | suppressions of rules that did not run were called unused, exit 1 | not judged |
| 16 | `lint` with `jsPlugins` | the rules of these plugins were left out without a word | a warning names them; `--suppress-all` and `--prune-suppressions` stop with exit 2 |
| 17 | `lint` with a rule of a plugin that nothing names | ignored without a word | `Plugin 'x' not found`, exit 2, as the npm package |

## Decision

rasp cannot run `jsPlugins`. It warns and does not fail: with exit 2 no project with `jsPlugins` could pass, and the task allows no option to turn that off. If you prefer exit 2, the place is `left_out_js_rules` in `crates/rasp-oxlint/src/lint.rs`.

## Projects

Findings are "oxlint / rasp". The last two columns are `lint --fix` with the project's own configuration, "before / now", where before is the official oxlint 1.98.0, whose fixer rasp had unchanged but for one rule.

| Project | Commit | Configuration | Findings | Broken files | Lost comments |
| --- | --- | --- | --- | --- | --- |
| toeverything/AFFiNE | `b809da93bd` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 0 |
| chartjs/Chart.js | `75ccd56ecb` | ESLint | 128 / 128 | 0 / 0 | 0 / 0 |
| Leaflet/Leaflet | `462326d476` | ESLint | 991 / 991 | 0 / 0 | 0 / 0 |
| acornjs/acorn | `9e3a9ebf2e` | ESLint | 1284 / 1284 | 0 / 0 | 0 / 0 |
| actualbudget/actual | `50547d2654` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 0 |
| cloudflare/agents | `1e22659ab1` | oxlint | 151 / 151 | 0 / 0 | 0 / 0 |
| nodeca/argparse | `36a3ad86c8` | ESLint | 6 / 6 | 0 / 0 | 0 / 0 |
| withastro/astro | `828cedfc80` | ESLint | 269 / 269 | 0 / 0 | 0 / 0 |
| caolan/async | `3921e54bd0` | ESLint | 109 / 109 | 0 / 0 | 3 / 0 |
| axios/axios | `336118113b` | ESLint | 285 / 285 | 0 / 0 | 0 / 0 |
| jashkenas/backbone | `79ce81ea7c` | ESLint | 190 / 90 | 0 / 0 | 0 / 0 |
| expressjs/body-parser | `3767560e6d` | ESLint | 17 / 17 | 0 / 0 | 0 / 0 |
| chalk/chalk | `96a79b9fd8` | none | 0 / 0 | 0 / 0 | 0 / 0 |
| cheeriojs/cheerio | `c9d97eb76d` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 2 |
| tj/commander.js | `6d7d1143f1` | ESLint | 65 / 65 | 0 / 0 | 0 / 0 |
| vuejs/core | `2f58b13776` | ESLint | 496 / 496 | 0 / 0 | 0 / 0 |
| d3/d3-array | `24c015e4d8` | ESLint | 62 / 62 | 0 / 0 | 0 / 0 |
| d3/d3-format | `36eed1a337` | ESLint | 13 / 13 | 0 / 0 | 0 / 0 |
| date-fns/date-fns | `a9739fb3e5` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 0 |
| iamkun/dayjs | `5dbb6d880b` | ESLint | 15 / 15 | 0 / 0 | 0 / 0 |
| debug-js/debug | `666dbc5068` | none | 4 / 4 | 0 / 0 | 0 / 0 |
| unjs/defu | `82632b66f5` | oxlint | 1 / 1 | 0 / 0 | 0 / 0 |
| drizzle-team/drizzle-orm | `3bcb6a27ec` | ESLint | 953 / 953 | 0 / 0 | 0 / 0 |
| mde/ejs | `f40249b8a8` | none | 10 / 10 | 0 / 0 | 0 / 0 |
| evanw/esbuild | `f6058f8364` | none | 747 / 747 | 0 / 0 | 0 / 0 |
| eslint/eslint | `1f911d79da` | ESLint | 730 / 730 | 0 / 0 | 0 / 0 |
| excalidraw/excalidraw | `c2afe49b0c` | ESLint | 268 / 268 | 0 / 0 | 1 / 0 |
| expressjs/express | `43fca52d28` | ESLint | 264 / 264 | 0 / 0 | 0 / 0 |
| fastify/fastify | `683453c473` | ESLint | 1375 / 1375 | 0 / 0 | 0 / 0 |
| jaredpalmer/formik | `91475adbf3` | ESLint | 80 / 80 | 0 / 0 | 0 / 0 |
| sindresorhus/got | `4167819633` | none | 4 / 4 | 0 / 0 | 0 / 0 |
| gruntjs/grunt | `50a8a68652` | ESLint | 10 / 10 | 0 / 0 | 0 / 0 |
| gulpjs/gulp | `61f22dc11b` | ESLint | 0 / 0 | 0 / 0 | 0 / 0 |
| unjs/h3 | `238aa8ae9e` | oxlint | 0 / 0 | 0 / 0 | 0 / 0 |
| handlebars-lang/handlebars.js | `13a7a67991` | oxlint | 10 / 10 | 0 / 0 | 0 / 0 |
| tailwindlabs/headlessui | `eea57cf46f` | none | 32 / 32 | 0 / 0 | 0 / 0 |
| honojs/hono | `e5918fd32b` | none | 132 / 132 | 0 / 0 | 0 / 0 |
| hoppscotch/hoppscotch | `f690151d3f` | ESLint | 318 / 318 | 0 / 0 | 0 / 0 |
| immerjs/immer | `06364d1444` | none | 166 / 166 | 0 / 0 | 0 / 0 |
| hapijs/joi | `7cfb3ce200` | ESLint | 489 / 489 | 0 / 0 | 0 / 0 |
| pmndrs/jotai | `75a9043288` | ESLint | 12 / 12 | 0 / 0 | 0 / 0 |
| jquery/jquery | `1bb74a971d` | ESLint | 156 / 156 | 0 / 0 | 0 / 0 |
| nodeca/js-yaml | `18af21fa17` | ESLint | 6 / 6 | 0 / 0 | 0 / 0 |
| jsdom/jsdom | `473a662223` | ESLint | 2121 / 2121 | 0 / 0 | 0 / 0 |
| sveltejs/kit | `023ad0dab3` | ESLint | 309 / 309 | 0 / 0 | 0 / 0 |
| koajs/koa | `87a110705c` | none | 57 / 57 | 0 / 0 | 0 / 0 |
| sindresorhus/ky | `1feef4d077` | none | 34 / 34 | 0 / 0 | 0 / 0 |
| kysely-org/kysely | `c1880f26df` | none | 543 / 543 | 0 / 0 | 0 / 0 |
| lit/lit | `42d7d267df` | ESLint | 332 / 332 | 0 / 0 | 0 / 0 |
| markdown-it/markdown-it | `3bd0cd70eb` | ESLint | 11 / 11 | 0 / 0 | 0 / 0 |
| markedjs/marked | `ccc160aa3b` | ESLint | 64 / 64 | 0 / 0 | 0 / 0 |
| mermaid-js/mermaid | `ef22d26f0e` | ESLint | 234 / 234 | 0 / 0 | 5 / 0 |
| isaacs/minimatch | `f9fa038ab9` | oxlint | 25 / 25 | 0 / 0 | 0 / 0 |
| developit/mitt | `6b41670516` | ESLint | 6 / 6 | 0 / 0 | 0 / 0 |
| moment/moment | `c2a703a4d8` | ESLint | 946 / 946 | 0 / 0 | 0 / 0 |
| vercel/ms | `4ff48cec09` | none | 0 / 0 | 0 / 0 | 0 / 0 |
| janl/mustache.js | `972fd2b27a` | ESLint | 79 / 79 | 0 / 0 | 0 / 0 |
| ai/nanoid | `194748e307` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 0 |
| unjs/nitro | `f247103a3b` | oxlint | 2 / 2 | 0 / 0 | 0 / 0 |
| isaacs/node-glob | `79618c6593` | oxlint | 18 / 18 | 0 / 0 | 0 / 0 |
| npm/node-semver | `10745038c1` | ESLint | 10 / 10 | 0 / 0 | 0 / 0 |
| npmx-dev/npmx.dev | `9bb2b4d5a5` | none | 0 / 0 | 0 / 0 | 0 / 0 |
| unjs/ofetch | `1dbc37fd1c` | ESLint | 2 / 2 | 0 / 0 | 0 / 0 |
| outline/outline | `5583d46d23` | oxlint | 206 / 206 | 0 / 0 | 0 / 0 |
| photonstorm/phaser | `f23171b8ca` | ESLint | 2598 / 2598 | 0 / 0 | 0 / 0 |
| vuejs/pinia | `963a3cf4ec` | none | 55 / 55 | 0 / 0 | 9 / 0 |
| PostHog/posthog-js | `282e325a30` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 0 |
| preactjs/preact | `c3867676f1` | oxlint | 198 / 198 | 0 / 0 | 0 / 0 |
| pugjs/pug | `c323ed3e63` | none | 105 / 105 | 0 / 0 | 0 / 0 |
| ljharb/qs | `1679b2a9ed` | ESLint | 46 / 46 | 0 / 0 | 0 / 0 |
| TanStack/query | `591530f522` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 0 |
| ramda/ramda | `18b27a4e1a` | ESLint | 51 / 51 | 0 / 0 | 0 / 0 |
| react-hook-form/react-hook-form | `6b1712d6d2` | ESLint | 442 / 442 | 0 / 0 | 0 / 0 |
| reduxjs/redux | `82edd722b2` | oxlint | 0 / 0 | 0 / 0 | 0 / 0 |
| rolldown/rolldown | `d556f22be7` | none | 4084 / 4080 | 0 / 0 | 0 / 0 |
| rollup/rollup | `ac5581e14b` | ESLint | 5453 / 5453 | 2 / 0 | 1 / 0 |
| vuejs/router | `4a7a9514ae` | oxlint | 61 / 61 | 0 / 0 | 0 / 0 |
| ReactiveX/rxjs | `aa809af2ec` | ESLint | 1040 / 1040 | 0 / 0 | 0 / 0 |
| getsentry/sentry-javascript | `1d22b6e37e` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 0 |
| socketio/socket.io | `14be6b2215` | ESLint | 368 / 368 | 0 / 0 | 0 / 0 |
| withastro/starlight | `4958a7d780` | ESLint | 11 / 11 | 0 / 0 | 0 / 0 |
| sveltejs/svelte | `2185d00b75` | ESLint | 953 / 953 | 0 / 0 | 0 / 0 |
| TanStack/table | `1c9b27536f` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 0 |
| mrdoob/three.js | `0fe7e6bb91` | ESLint | 3035 / 3035 | 0 / 0 | 0 / 0 |
| trpc/trpc | `cc244082da` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 0 |
| date-fns/tz | `9f391a0c7c` | none | 4 / 4 | 0 / 0 | 0 / 0 |
| jashkenas/underscore | `6b47c22d02` | ESLint | 46 / 27 | 0 / 0 | 0 / 0 |
| nodejs/undici | `1c13124331` | ESLint | 578 / 578 | 0 / 0 | 0 / 0 |
| uuidjs/uuid | `4337511b55` | none | 4 / 4 | 0 / 0 | 0 / 0 |
| fabian-hiller/valibot | `80bf019bae` | ESLint | 885 / 885 | 0 / 0 | 0 / 0 |
| validatorjs/validator.js | `9ff3424795` | ESLint | 141 / 141 | 0 / 0 | 0 / 0 |
| videojs/video.js | `5683a97edc` | none | 86 / 86 | 0 / 0 | 2 / 0 |
| vitejs/vite | `744c1c3c6a` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 0 |
| vitest-dev/vitest | `6dcac14e55` | oxlint | 5 / 5 | 0 / 0 | 0 / 0 |
| webpack/webpack | `de6b784280` | ESLint | 33191 / 33191 | 3 / 0 | 12 / 0 |
| cloudflare/workers-sdk | `acc1aba9c1` | oxlint | config needs packages that are not installed | 0 / 0 | 0 / 0 |
| websockets/ws | `2dcc2bbde8` | ESLint | 49 / 49 | 0 / 0 | 0 / 0 |
| yargs/yargs | `c2304a432b` | ESLint | 36 / 36 | 0 / 0 | 0 / 0 |
| colinhacks/zod | `43ef1883df` | none | 245 / 245 | 0 / 0 | 0 / 0 |
| pmndrs/zustand | `6fd8b3920f` | ESLint | 7 / 7 | 0 / 0 | 0 / 0 |

## Tests of the projects before and after `rasp lint --fix`

| Project | Files changed by lint | Before | After |
| --- | --- | --- | --- |
| async | 1 | 703 pass | 703 pass |
| axios | 1 | 717 pass | 717 pass |
| cheerio | 16 | 950 pass | 950 pass |
| dayjs | 1 | 793 pass, 1 fails | 793 pass, 1 fails |
| fastify | 1 | 2526 pass, 1 cancelled | 2526 pass, 1 cancelled |
| immer | 2 | 4714 pass | 4714 pass |
| joi | 3 | 1846 pass | 1846 pass |
| valibot | 6 | 3316 pass | 3316 pass |

Lint had nothing to repair in body-parser, chalk, commander.js, debug, defu, express, jotai, js-yaml, markdown-it, marked, ms, nanoid, node-semver, ofetch, qs, ramda, redux, underscore, uuid, validator.js and zustand, which pass, and in argparse, h3, handlebars.js, preact and ws, which have the same failures before and after. One timer test of underscore failed once on busy cores, with no file changed, and passed four times after that.

In Vue, Svelte and Astro files (pinia, core, svelte, starlight, npmx.dev, hoppscotch, headlessui, astro) every rule changed 2341 files: no script broken, no markup touched.

## Known differences

- **acorn**: files behind the symlink `node_modules/acorn` are reported under their real path.
- **backbone, underscore, rolldown**: rasp leaves out folders named `vendor` or `external` and says so.
- **12 projects marked in the table** need npm packages for their configuration. oxlint cannot start there without them; rasp runs the built-in rules or says what is missing.
- **With every rule on, tests of projects still fail**, as with oxlint: `eslint/sort-keys` changes the order of keys that code relies on (qs, express, js-yaml, underscore), and jest or vitest rules rewrite mocha tests. Both are rules that a project must turn on.
- With every rule on, 14431 comments differ after the repair (91217 with oxlint). Those that I looked at (eslint, workers-sdk, koa, got, debug) were reworded, not lost: `@param x - text`, or a capital letter at the start.

## For others

No fault of rasp was found outside the files of this task. One thing about its tests: `cargo test --test fmt_js_unformatted`, `--test grep_parity` and `--test ruff_parity` take any prettier, rg and ruff on the `PATH`, and an older one gives failures that look like faults of rasp. The message does not name the version.

Outside my files I changed `DIVERGENCES.md` (two sections) and `site/src/pages/docs/languages.astro` (one sentence).

## Checks

All in a Linux container with 4 cores, on `js-lint-far` with the newest `train-ci-parts` (4773365) merged. `main` did not hold #982 yet.

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, and clippy of the vendored crates as in CI: clean.
- `cargo check --target x86_64-pc-windows-msvc` stops here in the build script of `psm`, which wants the C compiler of Microsoft. In its place I ran `scripts/clippy-elsewhere.py`, as CI does: clean for Windows and macOS.
- `cargo test --workspace --no-fail-fast`: 8938 tests pass. 36 tests in 15 files failed, all of them comparisons with an official tool that is missing here (knip, vulture) or older than rasp names (prettier 3.10.2, ripgrep 14.1.0, ruff 0.16.9). With the named versions all 15 files pass. The last commit after this run only aligns a table of DIVERGENCES.md.
- `oxlint_parity` with the official oxlint 1.98.0: passes, so `--rules` is the same as before.
- The new tests fail with the program from before (`train-ci-parts`): 21 of 21, that is 16 in `js_fix_keeps_meaning`, 4 in `oxlint_js_plugins` and 1 in `oxlint_incomplete`.
- The new test files 30 times each, 10 at a time on 4 busy cores: 90 of 90 pass.
- As a user that is not root: `honest_files` (26), `lint_locked_folder`, `lint_positions`, `lint_shellcheck_batches`, `lint_not_utf8`, `lint_symlinked_files` and the files of this task pass.
- `scripts/bench.py count`, built as in CI: the largest rise is 0.3% (`files`), `lint cold` 0.0%, `lint warm` -1.3%.
- Files with a BOM, CRLF, no UTF-8, NUL, a shebang, a syntax error, nothing in them, or behind a symlink give the same bytes as oxlint after `--fix`. A file with 3000 nested arrays crashes the npm oxlint and not rasp.

## What could not be tried

- macOS and Windows, apart from clippy.
- Rules that need types (`--type-aware`, tsgolint) and rules of `jsPlugins`.
- `import/*`, `node/*` and `vue/*` against their ESLint originals. The repairs of the other rules were compared with ESLint and its plugins on four files that I wrote, not on all projects.
- The tests of acorn (its install hangs), mitt and mustache.js (not with this Node.js), got and hono (more than 100 seconds), ejs and yargs (not built here), and ky (its browser tests fail here without any change).

FIX READY 053bf7a33a3081201acaf15fbc83f213ab9ba0b8
