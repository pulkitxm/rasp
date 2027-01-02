# Check of the JavaScript and TypeScript rules copied from Biome, and of the comment rules

Branch `js-rules-check`, on top of 5a9b02bf (`one-settings-file-and-more-rules`).
Checked: the 35 rules `biome/<name>` that are new there, `no-comments`, `todo-comments`,
and, with fewer samples, the 41 other rules of the same crate. Beside them ran the
released Biome 2.6.4 on public projects.

## What was wrong and is repaired

One commit for each, and each has a test in `tests/lint_biome_rules.rs` unless another
file is named in the commit.

**In every copied rule**

1. A file with a decorator on a constructor parameter, or with a small syntax slip, was
   skipped without a word. So no copied rule found anything in most files of an Angular or
   Nest project.
2. Repairs lost comments or wrote code that does not parse, also the safe repair of
   `useWhile`. Now the file is read once with the repairs in it before they are written, and
   a repair that breaks it is left to you.
3. Biome takes every `.js` and `.ts` file for a module. In CommonJS files
   `noRedundantUseStrict` asked to remove a `"use strict"` that is needed,
   `noGlobalDirnameFilename` reported `__dirname` where nothing else exists, and
   `useStrictMode` found nothing.
4. The help beside a finding was made from the changed characters
   ("Replace `__` with `import.meta.`"). It is now a sentence.

**In single rules of the 35**: `noFlatMapIdentity`, `noGlobalDirnameFilename`,
`noProcessGlobal`, `noStringCaseMismatch`, `noSuspiciousSemicolonInJsx`, `noSvgWithoutTitle`, `noThisInStatic`,
`noUnnecessaryTemplateExpression`, `noUselessContinue`, `useArrowFunction`,
`useExportType`, `useNodeAssertStrict`, `useOptionalChain`, `useReactAsyncServerFunction`,
`useSimpleNumberKeys`, `useSingleJsDocAsterisk`, `useStaticResponseMethods`, `useStrictMode`.
The last column of the table says what was wrong in each.

**In the 41 others**: `noUselessElse` (names of the else met others), `useArraySome`
(jQuery), `noDelete` (value used), `noDoubleComparison` (objects, NaN), `useLiteralKeys`
(`["constructor"]`), `noFocusedTests` (another function called `fit`), `useArrayLiterals`
(`new Array(...sizes)`).

**In `no-comments` and `todo-comments`**: a comment after U+2028 or U+2029, which end a line
in JavaScript, was missed (test in `src/comments.rs`).

Nearly all of these faults are in Biome 2.6.4 too. Where rasp now differs from Biome's own
examples on purpose, `OTHER_THAN_BIOME` in the test lists the three places.

## Table per rule

| Rule | Biome | rasp | only Biome | only rasp | before: only Biome / only rasp | read | repair | faults repaired |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| noAssignInExpressions | 31376 | 14852 | 5 | 0 | 5 / 0 | 15 | none | none |
| noBarrelFile | 3511 | 3486 | 0 | 0 | 0 / 0 | 15 | none | none |
| noComponentHookFactories | 13952 | 13704 | 0 | 0 | 0 / 0 | 15 | none | none |
| noDuplicateParameters | 7 | 2 | 4 | 0 | 4 / 0 | 2 | none | none |
| noDynamicNamespaceImportAccess | 91 | 90 | 0 | 0 | 0 / 0 | 15 | none | none |
| noEvolvingTypes | 5858 | 5760 | 0 | 0 | 0 / 0 | 15 | none | none |
| noFlatMapIdentity | 6 | 2 | 4 | 0 | 0 / 0 | 6 | suggestion | async, generator, namespace and iterator reported; type arguments left behind |
| noForIn | 4481 | 4266 | 3 | 0 | 3 / 0 | 15 | none | none |
| noGlobalDirnameFilename | 3899 | 1967 | 1679 | 0 | 0 / 204 | 15 | suggestion | reported in CommonJS; repair wrote import.meta where it does not exist |
| noImplicitAnyLet | 3470 | 3400 | 0 | 0 | 0 / 0 | 15 | none | none |
| noOctalEscape | 4 | 3 | 0 | 0 | 0 / 0 | 3 | safe | none |
| noProcessGlobal | 22407 | 22133 | 0 | 25 | 1 / 8 | 15 | suggestion | repair made scripts to modules, several imports, import in a namespace |
| noReExportAll | 7161 | 7104 | 0 | 0 | 0 / 0 | 15 | none | none |
| noRedundantDefaultExport | 260 | 203 | 0 | 0 | 0 / 0 | 15 | none | none |
| noRedundantUseStrict | 4564 | 836 | 2882 | 0 | 5 / 1981 | 15 | suggestion | reported in CommonJS scripts |
| noSecrets | 77572 | 76912 | 4 | 0 | 82 / 78 | 15 | none | none |
| noStringCaseMismatch | 0 | 0 | 0 | 0 | 0 / 0 | 0 | suggestion | null and escapes; missed a letter after an escape; quotes broken |
| noSuspiciousSemicolonInJsx | 10 | 8 | 0 | 0 | 0 / 0 | 8 | none | semicolon after text in braces |
| noSvgWithoutTitle | 1483 | 1479 | 1 | 0 | 0 / 0 | 15 | none | title on the same line or in braces not seen; message |
| noThisInStatic | 1649 | 1644 | 2 | 0 | 2 / 0 | 15 | suggestion | super.method(), shadowed name, computed name |
| noUnnecessaryTemplateExpression | 16 | 16 | 0 | 0 | 0 / 0 | 15 | suggestion | new octal escape |
| noUnusedTemplateLiteral | 24152 | 24227 | 0 | 148 | 3 / 52 | 15 | safe | none |
| noUselessContinue | 766 | 747 | 0 | 0 | 0 / 0 | 15 | suggestion | continue in finally |
| noUselessStringRaw | 136 | 136 | 0 | 0 | 0 / 0 | 15 | none | none |
| noVoidTypeReturn | 308 | 308 | 0 | 0 | 0 / 0 | 15 | none | none |
| useArrowFunction | 100660 | 97731 | 120 | 0 | 217 / 145 | 15 | suggestion | constructors, lost statements, double parameters |
| useExportType | 64 | 64 | 0 | 0 | 0 / 0 | 15 | suggestion | exports in namespaces |
| useNodeAssertStrict | 562 | 562 | 0 | 0 | 0 / 0 | 15 | suggestion | loose comparisons made strict |
| useOptionalChain | 7709 | 7137 | 0 | 0 | 13 / 13 | 15 | suggestion | lost checks, null against undefined, assignments |
| useReactAsyncServerFunction | 13 | 13 | 0 | 0 | 0 / 0 | 13 | suggestion | async with a return type that is no promise |
| useSimpleNumberKeys | 228 | 227 | 1 | 0 | 1 / 0 | 15 | suggestion | large bigint, 0n, message |
| useSingleJsDocAsterisk | 435 | 317 | 85 | 4 | 0 / 2 | 15 | suggestion | lists and text taken for extra asterisks |
| useStaticResponseMethods | 92 | 91 | 0 | 0 | 0 / 0 | 15 | suggestion | json for redirect, relative address, quote, spread |
| useStrictMode | 1128 | 5323 | 3 | 4063 | 322 / 2 | 15 | suggestion | missed in CommonJS; repair broke sloppy scripts |
| useWhile | 248 | 166 | 0 | 0 | 0 / 0 | 15 | safe | safe repair lost comments and broke the syntax |
| all 35 | 318278 | 294916 | | | | | | |

- Counts are findings in 255 public projects. "only Biome" and "only rasp" leave out
  files that only one of the two reads: generated and minified files, folders that only one
  ignores, files with an `eslint-disable` comment (rasp obeys it, Biome does not) and files
  that the parser of rasp refuses (rasp reports the error once).
- "before" is the same comparison with the base, on the 164 projects it was run on.
- "read" is the number of findings read by hand in their source. Where it is under 15, it is
  every finding there was in all prepared projects. `noStringCaseMismatch` has none, so it was
  checked with made-up code only.
- The differences that are left are meant: `useStrictMode`, `noRedundantUseStrict` and
  `noGlobalDirnameFilename` in CommonJS scripts, `useArrowFunction` on constructors,
  `useSingleJsDocAsterisk` on lists, `useOptionalChain` where a value is set, and
  `noSvgWithoutTitle` with a title in braces. The findings of `noUnusedTemplateLiteral` and
  `noProcessGlobal` that only rasp has stand in `.yarn/sdks`, a folder that Biome skips. The
  few others that only Biome has stand in code that is broken on purpose, in the tests of
  parsers.
- The comparison ran before the last two small repairs, in `noSuspiciousSemicolonInJsx` (one
  finding fewer, in the documentation of Strapi) and a part of `useExportType` that was taken
  back (no finding in these projects).

## What proves the repairs

| What | Result |
| --- | --- |
| A comment at every place between two words of Biome's own examples and of made-up code, 28,476 files, every repair written | 0 syntax errors, 0 lost comments, 0 comments twice |
| All 20 repairing rules with suggestions on 250 public projects | 19,461 files changed, every one still parses (TypeScript 5.9 parser) |
| Type check before and after, 72 TypeScript projects, 555 changed files, without their packages installed | no new error that comes from a repair |
| 1,066 generated conditions run with 37 values before and after `useOptionalChain` | see "Still open" |
| The other repairing rules, run the same way | only `noDoubleComparison` and `useMathMinMax` differ, for null, undefined and NaN |
| `no-comments` beside the comments that Babel finds, 65,800 files of 140 projects | the same, except for folders that rasp ignores and U+2028, which is repaired |
| `todo-comments` and `no-comments` on strings, templates, regular expressions, URLs, JSX text, shebang lines, SQL and CSS in strings | no false alarm, none missed |
| Is a file a script? 6,548 files with changed findings beside Babel | 6,545 agree, the other three use `import.meta` and are right since then |

**Tests of real projects**, all repairs of the 35 rules written, suggestions too:

| Project | before | `--fix` | with suggestions |
| --- | --- | --- | --- |
| decimal.js | 30,083 pass | same | same |
| bignumber.js | 97,141 pass | same | same |
| express | 1,317 pass | same | same |
| koa, with type check | 821 pass | same | same |
| marked, with type check | 571 pass | same | same |
| ts-pattern | 560 pass | same | same |
| immer | 4,714 pass | same | same |
| markdown-it, with type check | 348 pass | same | same |
| pako, with type check | 236 pass | same | same |
| d3-shape | 269 pass | same | same |
| d3-scale | 430 pass, 6 fail | same | same |
| node-semver | 53 test files pass | same | same |
| debug | 16 pass | same | same |
| luxon | 1,184 pass, 38 fail | same | same |
| dayjs | 793 pass, 1 fails | same | same without `noProcessGlobal`, as its Jest does not know `node:process` |
| async | 703 pass | same | same without `useOptionalChain` and `useArrowFunction`, see "Still open" |

## Measurements

`scripts/bench.py count`, built as in the job "No command gets slower": no command needs more
than 0.6% more instructions than the base. `lint cold` -2.7%, `lint` -0.2%, `lint one` +0.6%,
`long line` +0.2%, all others between -0.2% and +0.0%. The program is 44,872 bytes larger.

(With counted characters in the columns, see "Still open", `long line` needed 10.1% more. That
is one more reason why that change was taken out.)

A file of 336 KB with 488 findings took 7.4 s with `--fix` before and takes 5.9 s now.

## Tests that ran

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and
  `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean. For the last one the C
  compiler was replaced by one that writes empty files, as `scripts/clippy-elsewhere.py` does.
- `tests/lint_biome_rules.rs`: 44 tests, 34 of them new.
- `cargo test --workspace --no-fail-fast`, in shares that ran side by side: 912 test programs,
  10,351 tests passed. 20 programs failed in that run: 16 compare with Knip, Vulture, ripgrep,
  ruff, oxlint or a certain Prettier that were not installed, the daemon tests missed a
  folder that had been removed by hand, and `biome_examples`, `lint_positions` and
  `lint_json_labels` showed two changes that went too far. Both were taken back.
- After that, with these tools installed: the 20 programs and all others about linting,
  JavaScript, comments, ignored files and reports again, 166 programs, 1,456 tests, 0 failed.
  The unit tests of `rasp` and of the 21 crates that test themselves: 2,384 tests, 0 failed.
- As a user that is not root, on a copy: `honest_files` (30 passed) and the 45 other test
  programs that take a permission away. All passed but one test of `rust_unchecked`,
  `rustup_installs_no_toolchain_unless_asked`: it was built with the path of a compiler in the
  home of root, which that user cannot open.
- Not run: macOS and Windows, and the tests that are marked as ignored.

## Decisions

- "`--unsafe-fixes`" is an option for Python only. For JavaScript the check used
  `--fix --fix-suggestions`, which writes the same class of repairs.
- A finding stays where only its repair is wrong. The repair is left to you then.
- A file without an import, an export or `import.meta` is a script when the nearest
  `package.json` says `commonjs`, or says nothing and the file uses `require`, `module` or
  `exports`. Without any sign it stays a module, as in Biome.
- `noComments` positions: `todo-comments` reports the start of the comment, not the marker,
  because `rasp-ignore` works by that line. Left as it is.

## Still open

- `useOptionalChain` can change a result when the checked value is `0`, `""`, `false` or `NaN`
  and a member of it is read or called further on: `a && a.b.c` gives `0`, `a?.b.c` throws.
  Types usually rule this out. It is a suggestion, as in Biome.
- `useArrowFunction` changes the source text of a function. One test file of async reads that
  text with `toString()` and fails then (3 tests). Nothing in the function shows it.
- `useOptionalChain` and `noProcessGlobal` write syntax and imports that very old tools do not
  know: Babel 6 in async, an old Jest in dayjs, and a browser has no `node:process`.
- `noThisInStatic` names the class, so a static method called on a subclass no longer sees the
  subclass. That is what the rule is for. Suggestion, as in Biome.
- `noDoubleComparison` and `useMathMinMax` differ for null, undefined and NaN. Suggestions.
- `noSecrets` is loud (most findings are long names, paths and hashes), and
  `noComponentHookFactories` takes every function with a capital letter for a component. Both
  are the same in Biome, and both are off unless they are named.
- `noFlatMapIdentity` reports `stream.flatMap((x) => x)` of a Node stream that comes from a
  function (one finding, in readable-stream). Nothing in the file shows that it is no array.
- `<!--` and `-->`, which old scripts can use as comments, are not found by `no-comments`.
- A report can offer a repair that `--fix` then leaves alone, because it is checked only when
  it is written.
- **Columns count bytes, not characters**, in every JavaScript and TypeScript finding, so after
  letters outside ASCII the column and the mark under the code are too far right. Biome and
  ESLint count characters. A repair was written and worked, but `tests/lint_positions.rs` and
  `tests/lint_json_labels.rs` fix the counting in bytes on purpose, and it touches every
  rule of oxlint. So it was taken out again: whoever owns these tests has to decide. The
  comparison in the table was made with counted characters, and no column differed then.
- `end_line` is the line of the start also for a finding over several lines, as before.

## For the release notes

- The rules copied from Biome now also look at files with parameter decorators (Angular, Nest)
  and read CommonJS files as scripts, so a project can see new findings of `useStrictMode` and
  fewer of `noRedundantUseStrict` and `noGlobalDirnameFilename`.
- No repair of a copied rule loses a comment or breaks the syntax any more, and many that
  changed what the code does are left to you.
- `no-comments` and `todo-comments` find a comment after U+2028 and U+2029.

READY 5de708dd3bd21980e3d62c9dae68c36b6689769e
