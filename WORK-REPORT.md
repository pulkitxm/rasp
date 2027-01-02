# STR2: strict means strict, and rasp lints itself

Base: one-settings-file-and-more-rules at 5a9b02bf. yaml-and-markdown-rules-2 was not finished when this was pushed, so nothing of it is in here.

## What was wrong and what changed

The 8 commits of strict-means-strict-3 and the 2 of rasp-lint-clean-3 are on top of the base, kept apart, each with a message that says what it repairs. New or changed while they were moved:

- Clippy of the first commit alone failed in two places (disable_directives.rs, suspicious_operation_groupings, and a `let _` in tests/biome_ignores.rs). Both are repaired in that commit, with the same meaning. Two commits were not formatted, now they are. A trial switch (RASP_TRIAL_WITHOUT_SHIPPED) is in no commit any more.
- tests/biome_ignores.rs and the underscore test in tests/lint_strict.rs failed because `rasp config migrate` works only in a Git repository. The tests now make one.
- Strict left every HTML rule off although Biome lints .html files without any setting. The 38 HTML rules that Biome 2.6.4 has on by default are now on as errors in `rasp check` with strict.
- With that, a template of Jinja, ERB or Handlebars would have failed as invalid HTML. Such a page is now a warning that says it is not checked, and a template tag is never reported as a wrong value.
- Strict reported every `$:` statement of a Svelte component as a label, 245 times in sveltejs/svelte. It does not any more.
- Two rules of Biome were missing in the table behind strict, `rasp config migrate` and the biome-ignore comments: noConstantCondition and noLeakedRender. The migration dropped noConstantCondition without a word.
- The guide of `rasp lint` names the 46 rules that only Biome has on by default. A test compares the list with the table. The guide of `rasp config` names the seven rules that report less in rasp.

## Decisions

- HTML rules in strict: on, because strict promises what Biome reports by default. A project can turn each one off in `[rules]`.
- A page with template tags that cannot be parsed: a warning and no error, as it already was for styles with template tags.
- The three places where rasp finds less and a small change could close the gap (`!!` inside of `&&`, `@ts-ignore` in .js files, `export {}` in .d.ts files) are only named in the guide, because those rules also run without strict and would change results of every project.

## Proof
