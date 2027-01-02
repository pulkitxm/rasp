# Review RLI1: `lint --fix` and the JavaScript and TypeScript rules

Base: `settings-with-review` (de3b7e760). Branch: `review-lint-fixes-1`.

## Verdict

With the repairs of this branch the area can go out. Without them it
cannot go out, because of finding 1: `lint --fix` loses an import.

One check is not complete: the whole workspace was built, but only about a
quarter of its test programs ran in the time given, see "Checks". The report is
later than the 100 minutes, because findings 9 to 14 came in at their end.

## The 23 repairs

The hashes of the brief are not on GitHub, so each repair was found by its title
on `wip-review-one-settings-file`. All repairs in the source were taken out, and
the test of each one failed without it. "Right" means: the test fails without the
repair, and neither reading it nor the runs below showed a fault. Neighbours were
tried by hand for the repairs about else and break, array literals, octal escapes,
redirects, Number, process, strict mode, svg titles, tokens and the escape in a
script. The others were only read and run over the files below.

| Brief | On the wip branch | Repair | Result |
| --- | --- | --- | --- |
| 2128cd74b | 763aa5e2 | Leave the unsafe fixes of Biome to a person in `rasp check` | right |
| ce45db56e | 6e51a1c9 | Offer no fix that leaves code that cannot be read | right, but it read the whole statement again for each finding: finding 7. It did not see code that moved into a comment: finding 2 |
| b2a752af5 | 8b1f51a8 | Move no code and no name into a comment when sorting imports | incomplete: the line `#!` was not looked at, finding 1 |
| 13aa7537e | 9407a68e | Cross no import that has braces and no names | right |
| d4a2d57de | 5001db19 | Write rel behind the comment of the last attribute | right |
| 6a97d695e | 9d3180da | Look for asterisks in comments byte by byte | right |
| 2beada940 | 92d7adcf | Suggest no code that does something else | right for its rules, incomplete for `noUnnecessaryTemplateExpression`: finding 5 |
| 9ae6294de | 2514f467 | Import process only for the bare name | right |
| 433f153bc | 79894768 | Match globs for dependencies below the repository only | right |
| 53b77b27e | 915c34c0 | Write a redirect as `Response.redirect` | right |
| e157d5781 | b93340cb | Count a break that leaves a switch early | right, labels and loops inside tried too |
| 7bb783682 | b03635fd | Start no line with an array that continues the line above | right |
| 9fe679a92 | 7b6d6b30 | Believe a package that says it is CommonJS | right |
| e7ba695b1 | eee9a136 | Cut a fix out of a file at whole characters | right |
| 6ce491167 | 405ea20c | Replace all octal escapes of a text in one run | right |
| 66c6ba367 | 276073f8 | Know the form of a Google OAuth token | right |
| cb652c1dd | 4874305c | Look at every member of a union for its type | right |
| 5cdf9825f | 5e868b9d | Keep an else whose code cannot stand alone | right |
| 94244fc31 | f17eec39 | Write Number only where it is read | right |
| 17b5b7c0e | 0a12ea81 | Read parameter decorators and a return at the top of a script | right |
| db62049b2 | 5aaf06e4 | Find the title of an svg that is written on one line | right |
| 7c4b5b033 | 374c8096 | Keep the escape that holds a script open | right |
| 77911c161 | e3fc3db7 | Notice faults that no test noticed | one of its tests compared the milliseconds of two runs and failed in 4 of 6 runs: finding 8 |

## Findings, each repaired in a commit of its own

Serious ones first. "In 0.1.10" says whether the released 0.1.10 does the same.

1. **`biome/organize-imports` lost an import with plain `--fix`.** In
   `#!/usr/bin/env node` + `import b from "b"; import a from "a";` the sorted
   import was written behind the `#!` line. The file still parses and `b` is
   gone. Not in 0.1.10, which does not have the rule. Test:
   `sorting_never_moves_code_or_names_into_a_comment`.
2. **Fixes wrote code behind a `//` comment.** Plain `--fix`:
   `export const a // names` + new line + `: Map<string, number> = new Map();`
   became `export const a // names = new Map<string, number>();`. With
   `--fix-suggestions` or `--fix-dangerously` also `sort-keys` and eight rules of
   Biome, such as `delete shop.sign // gone`. **In 0.1.10** (not the rules of
   Biome). Tests: `no_fix_writes_code_behind_a_line_comment`,
   `no_suggestion_puts_code_into_a_comment_or_takes_a_comment_away`.
3. **Fixes left files that no engine reads.** Plain `--fix` with
   `no-else-return`: `if (b) { return 1; } else { let x = 2; } var x;` became
   `let x` and `var x` in one block. The file is now read again before it is
   written. A fix that breaks it is left out and its finding stays. **In 0.1.10.**
   Test: `a_fix_after_which_a_file_cannot_be_read_is_left_out`.
4. **`import/no-duplicates` declared a default import twice** with plain `--fix`
   when a comment stands on the second import. **In 0.1.10.** Test:
   `a_default_import_is_not_named_twice`.
5. **`biome/no-unnecessary-template-expression` changed a character.**
   `` `\0${"1"}` `` became `"\01"`: the character 1 in a script, an error in a
   module. Only with `--fix-suggestions`. An existing test expected that text, so
   its input was changed and the old input is now a case that must stay as it is.
   Not in 0.1.10.
6. **Suggestions took comments away** in about 80 rules with `--fix-suggestions`
   or `--fix-dangerously`. **In 0.1.10.** Test:
   `a_suggestion_keeps_the_comments_in_the_code`.
7. **The rules of Biome took time with the square of the findings in one
   statement.** Each
   finding read the whole statement around it again. 600 arrays in one statement:
   13.17 billion instructions before, 3.19 billion after. Test:
   `the_fix_of_a_copied_rule_does_not_read_the_whole_statement_again`, which
   fails before and passes after. What is left is the printing of the whole file
   for each finding, which a commit of the other branch repairs, see "Open".
   Not in 0.1.10.
8. **A test failed by chance**: `a_byte_mark_moves_no_finding_in_a_page`. It now
   compares the findings and not the time.

### Found by an independent reader, proven and repaired after that

A review of this branch was put on `wip-review-lint-fixes-1` as `READ-FIRST.md`
while the last checks ran. Its points 1, 2, 5, 6, 7 and the weak tests were each
tried with a program first, and all were right. Points 5, 6 and 7 were faults of
the repairs above.

9. **Fixes of rules that need types, and of plugins in JavaScript, lost
   comments** with plain `--fix`: `b as /* cents */ number` became `b`. **In
   0.1.10.** Test: `a_fix_that_needs_types_keeps_the_comments`, with a stand-in
   for tsgolint. The same check for plugins has no test of its own.
10. **`organize-imports` never sorted imports below comments that begin or end
    alike**, such as `// the till` and `// the shop`. Test:
    `imports_below_comments_that_begin_or_end_alike_are_sorted`.
11. **A page kept `<script>debugger;</script>`** since finding 3 was repaired.
    Test: `a_fix_may_leave_a_script_empty`.
12. **An empty `//` stopped a fix** when the code has an address in a string.
    Test: `a_comment_without_words_stops_no_fix`.
13. **The second suggestion was written when the first one loses a comment.**
    Test: `no_other_suggestion_takes_the_place_of_one_that_loses_a_comment`.
14. **The test for default imports passed without its repair.** It now has a third
    import and fails without it. The tests for fixes that are left out now ask for
    the finding too.

Point 8 was left as it is, see "Choices". Points 3 and 4 belong to the session
that puts the reviews together.

## For 0.1.11

These faults of the released 0.1.10 need nothing but plain `--fix` and the rule
turned on. The repairs are the commits "Write no code behind a line
comment", "Leave a fix out after which a file cannot be read" and "Keep comments
in fixes that need types and in those of plugins". Take all three:
code behind a comment can also leave a file that still parses.

| Rule | What 0.1.10 writes |
| --- | --- |
| `typescript/consistent-generic-constructors` | `export const a // names = new Map<string, number>();` |
| `typescript/prefer-function-type` | `export type Name = // the name () => string;` |
| `no-else-return` | `let x` and `var x` in one block |
| any rule that needs types, such as `typescript/no-unnecessary-type-assertion` (tried with a stand-in for tsgolint) | `b` for `b as /* cents */ number` |
| `import/no-duplicates` | `import shop, { a } from './shop';` above `import shop from './shop'; // the shop` |

With `--fix-suggestions` and `--fix-dangerously` 0.1.10 also breaks files with
`sort-keys`, `unicorn/no-static-only-class`, `react/function-component-definition`,
`unicorn/no-useless-collection-argument`, `oxc/only-used-in-recursion`,
`typescript/no-empty-object-type` and `no-useless-escape`.

## What was measured

Every file was parsed before and after with the public oxc parser and its checks
for redeclared names, and the comments were counted.

| Run | Rewritten files | Cannot be read after it | Lost a comment |
| --- | --- | --- | --- |
| 0.1.10, each of 333 rules alone, examples with a comment at every position, all kinds of fixes | 66,744 | more than 100 | in about 80 rules |
| This branch, final code, the same | 75,411 | 0 | 0 |
| This branch, 8,800 files of 17 public repositories, each rule alone, all kinds of fixes | 33,154 | 0 | 0 |
| This branch, final code, the same files, all rules of oxlint at once, plain `--fix` | 5,279 | 0 | 0 |
| This branch, final code, the same, all kinds of fixes | 6,524 | 0 | 0 |
| This branch, final code, 3,000 made-up files of imports with comments between any two words, `organize-imports` | 2,399 | 0 | 0, and no name lost |

Rules whose work is to change comments (`capitalized-comments`, the `jsdoc`
rules, `ban-ts-comment`, `ban-tslint-comment`) are not counted as a loss.
The same examples with `#!`, `'use client'`, a byte mark and Windows line ends
were run too: no file broke and no `#!` line was lost. That a fix means the same was checked by reading
up to five changes in the public files of each of 103 rules that write with plain
`--fix`, not by running the programs.

The run of each rule alone over the public files was made before the repairs of
findings 7 and 9 to 14. All others were made with the final code.

Time of `no-else-return` with all its fixes in one file of 500, 1,000, 2,000 and
4,000 functions, when each fix breaks the file: 0.24, 0.36, 0.78 and 1.79
seconds. When none does: 0.02, 0.04, 0.03 and 0.08.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` pass.
- `scripts/clippy-elsewhere.py` passes for Windows and macOS. The plain
  `cargo check` for Windows stops in the C code of `psm`, as there is no C
  compiler for Windows here, so the script of CI was used in its place.
- The tests of the area pass: `lint_biome_rules` 25, `organize_imports` 9,
  `js_fix_keeps_meaning` 38, `lint_html_scripts` 13, `lint_written_types` 7,
  `html_and_json_rules` 25, `lsp` 108, the `oxlint_*` files, every `lint_fix_*` and
  three `check_fix_*`, all with the final code. The other `check_fix_*` ran before
  findings 9 to 14.
- `cargo test --workspace` without the crates that CI leaves out was **not run to
  its end**. 223 of about 937 test programs ran, those about linting first,
  with 2,870 tests passed, before findings 9 to 14 were repaired.
  Not run: most tests about other commands and the tests
  of the other crates. CI has to run them.
- Three tests failed there, none because of this branch. `help` and `help_short`
  of `oxlint_parity` failed because oxlint was installed through npm, which
  prints its usage line without a name. One test of `fmt_js_unformatted` compares
  with Prettier 3.10.3 and 3.10.2 is installed here. This branch changes no
  formatter.
- As a user that is not root: `honest_files` 30 and `daemon` 32 pass. Ten of the
  31 other files with tests about permissions pass too, and one test of
  `ci_import` fails only because that user has no cargo. The other 20 were not run
  that way.
- Instructions against the base, `scripts/bench.py count` with 120 files: start
  +0.0%, check cold -0.0%, lint cold -0.1%, lint -0.0%, lint one -0.0%, long line
  -0.0%. Both programs were built with less optimisation than a release, and the
  other commands of the script were not counted. Counted before findings 9 to 14,
  which change only how a fix is judged.

## Choices made here

- A suggestion that would lose a comment is no longer offered. The finding stays.
- A file that could not be read before the fix is not judged, so a fix is not
  refused for it.
- At most 128 trials are made to find the fixes that break a file. The rest stays
  as a finding. With more than about 64 such fixes in one file the later fixes may
  never be written. That is safe and rare, so it was left (point 8 of the reader).

## Open

- `wip-review-one-settings-file` has the commit "Find the change of a fix without
  printing the whole file". It changes the line above the one that finding 7
  changes in `problems` in `crates/rasp-biome-rules/src/lib.rs`, so a merge has a
  small conflict there: keep `change_between(...)` from there and
  `drop_unreadable_fixes` from here. Both are needed for time in proportion to
  the findings.
- The parser of Biome takes about 50 seconds for a test file of Babel with 25
  nested `a ? (b) : c =>`. The time doubles with each level. Only with a rule of
  Biome turned on, and no real file came near it.
- A file is read by each rule of Biome on its own, so 70 of them at once are slow.
- `vitest/hoisted-apis-on-top` writes `vi.mock` above a `'use client'` at the top of
  the file, which is then no directive any more. Only seen in made-up tests.
- Inserted lines end with `\n` in a file with Windows line ends. The code is right.

## For the release notes

- `lint --fix` no longer moves code behind a `//` comment, and no longer writes a
  file that cannot be read. Such a fix is left out and the finding stays.
- `--fix-suggestions` and `--fix-dangerously` keep every comment.
- `import/no-duplicates` no longer names a default import twice.
- Fixes of rules that need types, and of JavaScript plugins, keep comments too.

READY 1eadf9ef39b5c74cdfd385d50141ad3bffa36f21
