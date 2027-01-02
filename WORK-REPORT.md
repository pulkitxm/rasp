# JSR5: check of the JavaScript and TypeScript rules from Biome and of the comment rules

NOT FINISHED. Ended early because WRAP-UP.md asked for it. There is no READY line on purpose. Another session continues from here.

## Where the work is

- `js-rules-check-5` holds the clean series: 27 commits on `origin/one-settings-file-and-more-rules` (5a9b02bf), one for each repair. It does not hold the last repairs (see the next point).
- `wip-js-rules-check-5` holds everything, in "Work in progress" commits. What it has beyond the clean series is `git diff 07349314 origin/wip-js-rules-check-5` (without WORK-REPORT.md and WRAP-UP.md): the six points of the independent reader. They still have to become clean commits on top, one for each point.

## What was wrong and is repaired in the clean series

- `no-comments` kept prose that only starts like a directive, and reported comments that tools read (`#__PURE__`, `sourceMappingURL=`, `@vue-expect-error`, `$FlowFixMe`).
- `todo-comments` showed a marker deep in a block at the first line, and only the first marker.
- A `//` comment did not end at CR, U+2028 and U+2029, and `//` in a shebang line counted as a comment.
- A suggested fix deleted comments. A fix wrote bare line feeds into files with Windows line ends.
- Every finding built its fix, also without `--fix`.
- The rules in the table below that say "repaired".

## The six points of the independent reader (only on wip)

1. `no-string-case-mismatch` wrote `"A"B"`. Proven, repaired, test added.
2. `no-unnecessary-template-expression` joined `"\1"` and `"2"` to `"\12"`. Repaired: no fix there. The case `\0` still becomes `\x00`, which is right; the reader wanted the version of the new base, so decide when the two are joined.
3. `use-single-js-doc-asterisk` damaged ` ** **bold** x`. Proven, repaired, test added.
4. `no-comments` reported `// region: helpers` in Rust. Proven, repaired, test added.
5. Quadratic time. Proven: a file with 4,000 functions that each hold `"use strict"` and `__dirname` took 24.9 s with all 35 rules, now 0.2 s. The kind of a file is found once. A growth test with 20,000 functions is added.
6. The differences from Biome: `DIVERGENCES.md` already lists each of them (section "JavaScript and TypeScript: where the rules from Biome say less or repair less"). The guide of `rasp lint` now links to it.

READ-FIRST.md is deleted because all six points are done in the code. Two of its requests are NOT done: a clean commit for each point, and the move onto `origin/wip-settings-with-all-reviews`. Its table of which side is right where both changed the same is in commit aa3a827e. I did not start the move, because the base named in my task is `origin/one-settings-file-and-more-rules`.

## Table per rule

265 public projects, 260 of them comparable, next to Biome 2.6.4. The columns are findings. The counts of rasp are from a build before the last repairs; `use-strict-mode`, `no-component-hook-factories`, `use-single-js-doc-asterisk` and `use-arrow-function` have changed since. The differences were looked through in groups by cause, with samples: disable comments that rasp respects, minified and git-ignored files, files that Biome skips, syntax errors, and the intended differences of DIVERGENCES.md. Two are open: see below.

| Rule (`biome/`) | Biome | rasp | Read by hand | Result |
|---|---|---|---|---|
| `no-assign-in-expressions` | 57276 | 56330 | 15 | no fault found |
| `no-barrel-file` | 11105 | 10996 | 15 | no fault found |
| `no-component-hook-factories` | 31027 | 30891 | 15 | repaired: constructors |
| `no-duplicate-parameters` | 686 | 6 | 6 (all) | no fault found |
| `no-dynamic-namespace-import-access` | 209 | 222 | 15 | no fault found |
| `no-evolving-types` | 8413 | 8378 | 15 | no fault found |
| `no-flat-map-identity` | 8 | 7 | 7 (all) | repaired: async, generator and destructuring callbacks |
| `no-for-in` | 6871 | 7179 | 15 | no fault found |
| `no-global-dirname-filename` | 8073 | 4760 | 15 | repaired: CommonJS files; kind of file found once |
| `no-implicit-any-let` | 4813 | 4782 | 15 | no fault found |
| `no-octal-escape` | 12 | 13 | 13 (all) | no fault found |
| `no-process-global` | 42562 | 42952 | 15 | repaired: one import, only where it works |
| `no-re-export-all` | 16705 | 16550 | 15 | no fault found |
| `no-redundant-default-export` | 780 | 783 | 15 | no fault found |
| `no-redundant-use-strict` | 11300 | 675 | 15 | repaired: CommonJS files; kind of file found once |
| `no-secrets` | 68345 | 71582 | 15 | no fault found |
| `no-string-case-mismatch` | 0 | 0 | 0 (none in the corpus, only fixtures) | repaired: escapes and quotes in the value |
| `no-suspicious-semicolon-in-jsx` | 36 | 30 | 15 | no fault found |
| `no-svg-without-title` | 4959 | 4944 | 15 | repaired: title right after the tag |
| `no-this-in-static` | 2814 | 2704 | 15 | repaired: own class only, `super`, typed `this` |
| `no-unnecessary-template-expression` | 125 | 112 | 15 | repaired: old octal escapes before a digit |
| `no-unused-template-literal` | 69597 | 68841 | 15 | repaired: lone carriage return (safe fix) |
| `no-useless-continue` | 354 | 344 | 15 | repaired: `continue` in `finally` |
| `no-useless-string-raw` | 286 | 282 | 15 | no fault found |
| `no-void-type-return` | 591 | 589 | 15 | no fault found |
| `use-arrow-function` | 159524 | 177441 | 15 | repaired: functions used as a class, line comments, double names, lost statements |
| `use-export-type` | 165 | 184 | 15 | no fault found |
| `use-node-assert-strict` | 1737 | 1767 | 15 | no fault found |
| `use-optional-chain` | 13309 | 17795 | 15 | no fault found |
| `use-react-async-server-function` | 20 | 20 | 15 | repaired: return type that is no promise |
| `use-simple-number-keys` | 430 | 937 | 15 | repaired: keys no number can hold |
| `use-single-js-doc-asterisk` | 762 | 743 | 15 | repaired: 4 faults (bitwise not, one-line comment, lists, bold text) |
| `use-static-response-methods` | 329 | 328 | 15 | repaired: redirects |
| `use-strict-mode` | 1703 | 633 | 15 | repaired: no fix where strict mode does not parse; CommonJS packages |
| `use-while` | 569 | 445 | 15 | no fault found |
| `no-comments` | - | 1,583,812 | 20 | repaired, see above |
| `todo-comments` | - | 11,877 | 20 | repaired, see above |

## What is proven

- On the final state of wip, with the six points: `tests/lint_biome_rules.rs` 35 passed, `tests/native_rules.rs` 29 passed, none failed; `cargo fmt --all --check` is clean. The tests for the six points were not run against the old code; points 1, 3, 4 and 5 were shown by hand to fail before.
- Before the six points: unit tests `--bin rasp` 1689 passed, 0 failed, 11 ignored.
- No panic on test262 (54,635 files) and the cases of TypeScript (13,347 files).
- Comment rules, with a build before the repair of shebang lines and line ends: 1,679,977 true comments in 321,305 files, 1,583,812 reported at the true place, 1 false alarm (shebang, repaired since). Of the rest, the explained causes are directives, licences, git-ignored files and comments behind CR, U+2028 or U+2029 (repaired since).
- Fixes over the corpus: safe fixes in 41 projects (1,334 changed files) and suggestions in 37 projects (2,796 files): every file still parses, no comment lost, no safe fix changed the syntax tree. The run was stopped there, so about 225 projects are NOT covered.
- Speed: a file of 1.8 MB with all 35 rules took more than 50 s (stopped there), now 2.2 s. Writing 1,058 fixes of `use-arrow-function` into it takes 12 s in place of 31 s.
- Own tests of public projects, before and after the fixes, with a build before the last repairs: the same result after both kinds of fix for qs, express, jsonwebtoken, commander, zustand, minimatch, pako, redux, immer, yup, winston, debug, node-glob, UglifyJS, terser; the same after the safe fixes for luxon.
- These project tests found real faults that are repaired since, but the tests were NOT run again: koa, postcss, yargs, dotenv, dayjs (default import), pino (mock of a module).
- One more failure than before, NOT explained, perhaps only load on the machine: swr (397 to 396), enquirer (180 to 179), nodemon (166/1 to 160/9 to 183/16), reselect (time limits).

## Still open

1. Clean commits for the six points, then the move to the new base.
2. The message of "End a comment of a script where its line ends" says that the rule now agrees with the parser on 1.68 million comments. That was not measured again after the repair: measure it or drop the sentence.
3. Project tests again with the final build and no other load: all in the last two points above, and luxon with suggestions, cheerio, ky, marked, ajv, semver, fastify.
4. The fix run over the rest of the corpus.
5. Clippy for every commit of the clean series passed for the first 9 (up to "Report only a flatMap callback"), then it was stopped.
6. Not run on the final state: the full unit tests, `cargo test --workspace --no-fail-fast`, clippy on all targets, the Windows check, the tests without root (tests/honest_files.rs), `scripts/bench.py count`.
7. `no-this-in-static`: 123 findings of Biome that rasp leaves out; samples are all `static open(this: T)`, the intended difference.
8. rasp reports a file twice when its folder is also reached through a symlink (zod, qwik, tldraw). This is the engine, not these rules.
9. `--fix` makes up to ten passes, and one fix costs about 11 ms in a file of 1.8 MB, so huge files stay slow. The fix run over whole large projects (calcom, angular, echarts, babel) took minutes; the cause is not found.

Left as in Biome on purpose: `"\08"` is not found; `<svg />` is not found; the false alarms of `no-secrets` by entropy; `use-node-assert-strict` and `use-strict-mode` can change what code does and stay suggestions; `export { type T } from` to `export type` drops the load of the module, a suggestion.

## For the release notes

- The fixes of the rules from Biome no longer break CommonJS files, constructors, keys, doc comments and strings, and no suggested fix deletes a comment.
- Linting with the rules from Biome is much faster on large files, because a fix is only built when it is asked for.
- `no-comments` and `todo-comments` read JavaScript and TypeScript comments where the language does, and show each marker on its own line.
