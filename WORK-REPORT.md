State: in progress, numbers marked with @@ follow.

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
5. Columns in a line with letters outside ASCII counted bytes. They count characters now, in
   every JavaScript and TypeScript finding of `rasp lint`, as the SARIF report always said.

**In single rules of the 35**: `noFlatMapIdentity`, `noGlobalDirnameFilename`,
`noProcessGlobal`, `noStringCaseMismatch`, `noSvgWithoutTitle`, `noThisInStatic`,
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

@@TABLE@@

- Counts are findings in @@N@@ public projects. "only Biome" and "only rasp" leave out
  files that only one of the two reads: generated and minified files, folders that only one
  ignores, files with an `eslint-disable` comment (rasp obeys it, Biome does not) and files
  that the parser of rasp refuses (rasp reports the error once).
- "before" is the same comparison with the base, on the @@N0@@ projects it was run on.
- "read" is the number of findings read by hand in their source. Where it is under 15, it is
  every finding there was in all prepared projects. `noStringCaseMismatch` has none, so it was
  checked with made-up code only.
- The differences that are left are meant: `useStrictMode`, `noRedundantUseStrict` and
  `noGlobalDirnameFilename` in CommonJS scripts, `useArrowFunction` on constructors,
  `useSingleJsDocAsterisk` on lists, `useOptionalChain` where a value is set, and
  `noSvgWithoutTitle` with a title on the same line.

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

@@REAL@@

## Measurements

@@BENCH@@

A file of 336 KB with 488 findings took 7.4 s with `--fix` before and takes 5.9 s now.

## Tests that ran

@@TESTS@@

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
- `<!--` and `-->`, which old scripts can use as comments, are not found by `no-comments`.
- A report can offer a repair that `--fix` then leaves alone, because it is checked only when
  it is written.
- `end_line` is the line of the start also for a finding over several lines, as before.

## For the release notes

- The rules copied from Biome now also look at files with parameter decorators (Angular, Nest)
  and read CommonJS files as scripts, so a project can see new findings of `useStrictMode` and
  fewer of `noRedundantUseStrict` and `noGlobalDirnameFilename`.
- No repair of a copied rule loses a comment or breaks the syntax any more, and many that
  changed what the code does are left to you.
- Columns of `rasp lint` in JavaScript and TypeScript count characters. Only lines with
  letters outside ASCII change.
- `no-comments` and `todo-comments` find a comment after U+2028 and U+2029.
