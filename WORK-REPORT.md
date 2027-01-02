# Work report: the JavaScript rules from Biome and the comment rules (JSR5, finished as js-rules-check-5-done)

Base: origin/settings-with-all-reviews (8274f3c7). 26 commits, one for each repair; each message says what was wrong.

## What was wrong and what changed

Comment rules:

- `no-comments` kept prose that only starts like a directive, and reported comments that tools read (`#__PURE__`, `sourceMappingURL=`, `@vue-expect-error`, `$FlowFixMe`). Outside of scripts it reported `// region: helpers`.
- `todo-comments` showed a marker deep in a block at the first line, and only the first marker.
- A `//` comment did not end at CR, U+2028 and U+2029, and `//` in a shebang line counted as a comment.

Fixes that broke or changed code:

- CommonJS files: `no-redundant-use-strict` removed a `"use strict"` that counts, `no-global-dirname-filename` wrote `import.meta`, `no-process-global` wrote imports, one for each use.
- `use-arrow-function` rewrote functions that are used as a class, wrote an arrow behind a line comment and dropped statements behind a `return`.
- `no-useless-continue` removed a `continue` in `finally`, `no-flat-map-identity` changed results, `use-simple-number-keys` changed keys, `no-this-in-static` lost the receiver of `super.x()`, `use-static-response-methods` broke addresses with quotes, `no-unused-template-literal` wrote a string over two lines, `use-strict-mode` wrote the directive where the file no longer parses, `use-react-async-server-function` made functions async whose type is no promise, `use-single-js-doc-asterisk` removed the bullets of a list.
- Fixes wrote bare line feeds into files with Windows line ends.
- `no-component-hook-factories` took a constructor for a component.

Speed: every finding built its fix, also without `--fix`; and three rules walked the whole file for each finding.

## The six points of the independent reader

| Point                                                                                           | State                                                                                       |
| ----------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| 1 `no-string-case-mismatch`, 2 `no-unnecessary-template-expression`, 3 doc comments of one line | The base repaired them as well. Its version stays, as the reader says; tests are added here |
| 3 a list with `*` in a doc comment                                                              | own commit                                                                                  |
| 4 `// region: x` outside of scripts                                                             | own commit                                                                                  |
| 5 time that grows with the square                                                               | own commit, growth test with 20,000 functions                                               |
| 6 list of differences from Biome                                                                | DIVERGENCES.md, and a link in the guide of `rasp lint`                                      |

Where both sides repaired the same, the commits of this branch were dropped: printing a repaired file, doc comments of one line, escapes in capitals, titles of a drawing, a null character in front of a digit.

## What is proven

- `cargo fmt --all --check` clean. Clippy with `-D warnings` on Linux, and with `scripts/clippy-elsewhere.py` for Windows and macOS, finds nothing in the code of this branch. The base itself is red in seven places (`src/fmt/biome/kept.rs`, `src/workspaces/far/manifests.rs`, `tests/pipeline_far.rs`, and `has_told_that_it_waits` on Windows). The first six are repaired on `wip-rows-finished-c-8` and `wip-links-and-php-repaired-9`, the last on `rows-finished-a-10`. I lent those repairs for the clippy runs and did not commit them here.
- Whole test suite, 12,756 tests, in three parts. Failures that are left, all in the base and not in files of this branch: `the_installed_programs_name_the_same_options` (the `dnf` of this machine), `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` (the test expects the wrong column; repaired on `wip-open-points-of-the-review-8`), `every_test_program_that_sends_a_signal_can_do_so_in_the_background` (repaired on `rows-finished-a-10`). Two watch tests failed while the machine ran out of memory, and two Go tests because the Go sources had no `test` folder here; all four pass since.
- 41 test files that take permissions away or belong to this area, once more as a user that is not root: all pass, `honest_files` included.
- The site builds, `rasp fmt --check` and `rasp check` are clean. `rasp spell` reports two misspelled names of hooks in `tests/hooks_migrate_meaning.rs` of the base, where the slip is meant.
- Fixes compared with Biome 2.6.4, rule by rule, for 37 rules on 400 to 1,500 random files of 50 public projects. In two files both wrote a fix and the results differ (`no-useless-else`; rasp leaves more as it is). In all other differences rasp writes no fix where Biome does: mostly CommonJS files; a sample for each rule was read, and no fault of rasp was found.
- Fixes with suggestions, all copied rules at once, on 13 public projects (up to 1,500 files each, 4,792 changed files): every changed file still parses, no comment is lost, and no new unbound name appears apart from the two faults named below.
- `scripts/bench.py count` against the base, limit 3%: 31 commands, the highest is `fmt rust` with +1.3%, every other is at most +0.1%. The binary is 7 KB smaller.

## Still open

- The own tests of koa, postcss, yargs, dotenv, dayjs, pino, swr, enquirer, nodemon, reselect, luxon, cheerio, ky, marked, ajv, semver and fastify before and after the fixes. The environment of this session refused the run. Only two of them got as far as a result: postcss (829 of 832 before and after the safe fixes) and yargs (848 passing before and after, its safe fixes change nothing).
- Two faults of suggested fixes that Biome 2.6.4 has too, found at the very end: `use-import-extensions` writes `./a.core.js.ts` for `./a.core.js`, and `no-focused-tests` renames the call of a function of your own that is called `fit`. They are repaired on `rows-finished-a-10-next`, not here.
- Rules that read the project (`no-undeclared-dependencies`, `no-private-imports`, `use-import-extensions`, `no-deprecated-imports`) read the same `package.json` again for every file. With a very large one (date-fns) that costs about 4 ms for each file and rule, and `--fix` up to ten times that. The base is the same.
- `--fix` in one file with very many findings still grows faster than the file. The base is the same.
- `origin/wip-js-rules-check` of another session works on the same rules at the same time. Where both repaired the same, compare the tests before you take both.

Left as in Biome on purpose: `"\08"` is not found; `<svg />` is not found; false alarms of `no-secrets` by entropy; `use-node-assert-strict` and `use-strict-mode` can change what code does and stay suggestions; `export { type T } from` becomes `export type`, which no longer loads the module, as a suggestion.

## For the release notes

- The fixes of the rules from Biome no longer break CommonJS files, constructors, keys, doc comments and strings, and no suggested fix deletes a comment.
- Linting with the rules from Biome is much faster on large files, because a fix is only built when it is asked for.
- `no-comments` and `todo-comments` read JavaScript and TypeScript comments where the language does, keep the comments that tools read, and show each marker on its own line.

READY 32292814ffce942c21e28203886d222cfbf995c6
