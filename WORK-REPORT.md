# JSR5: check of the JavaScript and TypeScript rules from Biome and of the comment rules

Work in progress. The commits of the clean series are made from this branch with a script; the numbers below are filled in as the runs end.

## What was wrong and what changed

Each line is one commit with its own made-up test.

- `no-comments` kept prose that only starts like a directive ("// global state of the shop") and reported comments that tools read (`#__PURE__`, `sourceMappingURL=`, `@vue-expect-error`, `$FlowFixMe`).
- `todo-comments` showed a marker deep in a block at the first line of the block, and only the first marker.
- A `//` comment did not end at CR, U+2028 and U+2029, and `//` in a shebang line was a comment.
- A suggested fix deleted comments.
- Every finding built its fix, also without `--fix`. One file of 1.8 MB with 1,752 findings took more than 50 seconds (stopped there), now 2.2 seconds.
- A fix wrote bare line feeds into files with Windows line ends.
- Fixes that broke or changed code: `noUnusedTemplateLiteral` (safe fix), `noFlatMapIdentity`, `noUselessContinue`, `useSimpleNumberKeys`, `useSingleJsDocAsterisk` (3 faults), `useArrowFunction`, `useStaticResponseMethods`, `noStringCaseMismatch`, `noThisInStatic`, `noRedundantUseStrict`, `noGlobalDirnameFilename`, `noProcessGlobal`, `useStrictMode`, `noUnnecessaryTemplateExpression`, `useReactAsyncServerFunction`.
- False alarms: `noComponentHookFactories` (constructors), `noSvgWithoutTitle` (title right after the tag), `noFlatMapIdentity`, `noThisInStatic`, CommonJS files in three rules.
- Missing: `useStrictMode` in a package with `"type": "commonjs"`.
