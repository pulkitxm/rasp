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

Five more commits repair what a reader left in READ-FIRST.md on the wip branch (commit cac51dc0). Each point was first reproduced with the program as it was:

- A comment such as `eslint-disable-next-line react-hooks/exhaustive-deps`, `react/jsx-key` or `no-cond-assign` did not silence the rule of Biome that strict has instead of the named one, so findings that a project had silenced came back. Comments now reach the rule that stands in, and one above the dependency list counts for the whole hook.
- Strict overruled `style = "off"` in the categories, rules that a file in `extends` turns off, and an override that names `react/exhaustive-deps`. All three count now.
- A package whose `rasp.toml` only says `preset = "recommended"` stayed strict in `rasp lint`, and one that only says `preset = "strict"` lost the `[lint.javascript]` of the folders above or went past an `.oxlintrc.json` there. Both are repaired, with patterns and paths still read from the folder that holds them.
- Under strict, `rasp lint` and `rasp hooks migrate` no longer said that an `eslint.config.js` is not read. They do again.
- Three sentences in the guides were wrong (what the CSS rules read, which rules are errors, the times of strict).

## Decisions

- HTML rules in strict: on, because strict promises what Biome reports by default. A project can turn each one off in `[rules]`.
- A page with template tags that cannot be parsed: a warning and no error, as it already was for styles with template tags.
- The three places where rasp finds less and a small change could close the gap (`!!` inside of `&&`, `@ts-ignore` in .js files, `export {}` in .d.ts files) are only named in the guide, because those rules also run without strict and would change results of every project.
- READ-FIRST.md asks to move to wip-settings-with-all-reviews. Not done: the task names one-settings-file-and-more-rules as the base, and that branch has not moved.
- READ-FIRST.md point 5 asks for Biome's own levels, or for css-duplicate-properties, css-important-styles and css-descending-specificity as warnings. Not done: the guides of the base already promise that almost every rule is an error under strict. In the 16 projects below Biome gives 10,127 errors, 50,305 warnings and 5,619 notes, so strict does make errors of much that Biome only warns about. The guide says so now, and a category can be set to `warn` as a whole. This is the one decision that the owner may want to change, in `Levels::of_rule` in src/lint_javascript/strict.rs and in the catalog in src/rules.rs.
- The time after which a signed token counts as live stays fixed at the start of 2027. With the clock of the machine the same file would give two answers on two days, and kept results would be wrong.

## Proof

### Tests

All on Linux, in a container without some hosts of the network.

- The full run of CI (`cargo nextest run --config .github/tests.toml --workspace`, without the vendored oxc crates, as CI does), in three parts: 12,499 of 12,499 passed. The unit tests of the vendored oxc crates cannot be built, here and on the base, because their test dependencies are not in the repository, so `cargo test --workspace` stops there.
- The program without default features: 1,384 of 1,384. The vendored parsers for CSS and Markdown: 10 of 10 and 76 of 76.
- As a user that is not root: 57 test programs that take a permission away, all pass, honest_files 30 of 30 and hostile_trees 4 of 4 among them.
- Comparison with RuboCop 1.93.0: 357 of 357 before the last five commits, which touch nothing of Ruby. With RuboCop 1.90.0: 351 of 351.
- Site: 346 pages built with this program, `bun test` 197 pass and 1 cannot run here because it needs WebKit.
- scripts/verify-install.sh with 0.1.10 gives the same output as before the change.
- `cargo fmt --all --check` and both clippy commands of CI pass for every commit alone. scripts/clippy-elsewhere.py passes for Windows and macOS. Plain `cargo check --target x86_64-pc-windows-msvc` cannot run here, because a C dependency needs the compiler of Microsoft.
- `rasp lint --deny-warnings` (with the Dart SDK, so with dart analyze of crates/rasp-dart/compare), `rasp --deny-warnings` and `rasp fmt --check` on this repository exit with 0. No workflow was started, so the CI job "rasp checks itself" has not run on GitHub yet. After the lint run came one function for the build without default features and the format of one page; clippy, `rasp --deny-warnings` and `rasp fmt --check` passed again after them.
- The secrets rule of strict finds a tracked key behind .gitignore, where the base finds none, and `[files] exclude` still wins: tests in the branch.

Each new test was also run against the program without the change: the six tests for the points of READ-FIRST.md all fail there and pass now.

### Biome 2.6.4 and strict on 16 public projects

The final program, without any config but `preset = "strict"`, against Biome with its defaults. "Same" is the same mistake in the same file by an equal rule.

| Project       |   Same | Only rasp, rule that Biome has too | Only rasp, rule of oxlint | Only Biome |
| ------------- | -----: | ---------------------------------: | ------------------------: | ---------: |
| astro         |  5,549 |                                180 |                        19 |      2,525 |
| cal.diy       |  4,789 |                                127 |                        18 |      1,539 |
| date-fns      |  1,027 |                                 20 |                         5 |         20 |
| drizzle-orm   |  6,774 |                              1,072 |                        11 |        206 |
| excalidraw    |  2,359 |                                 52 |                        14 |        898 |
| hono          |  1,264 |                                112 |                         8 |        777 |
| nitro         |  1,618 |                                 12 |                         0 |        121 |
| query         |  3,352 |                                 41 |                         9 |        904 |
| redux-toolkit |  3,696 |                                 47 |                         8 |        366 |
| shadcn-ui     |  3,339 |                                143 |                        41 |        799 |
| svelte        |  2,868 |                                395 |                        22 |      7,198 |
| trpc          |  2,717 |                                177 |                         1 |        332 |
| vite          |  1,813 |                                 78 |                         4 |        250 |
| vue-core      |  5,551 |                                439 |                        25 |        175 |
| zod           |  2,732 |                                423 |                        17 |        147 |
| zustand       |    339 |                                  1 |                         2 |          7 |
| **Sum**       | 49,787 |                              3,319 |                       204 |     16,264 |

Reasons for what only Biome reports:

- 2,001 stand under an `eslint-disable` comment, which rasp follows and Biome does not read. Without those comments the sums are 51,788, 3,389, 212 and 14,263. The reasons below are for these 14,263:
- 9,740 names that Biome calls unused although the template of the .svelte, .astro or .vue file uses them
- 1,500 unused parameters in front of a used one, or the import of React
- 1,129 in the seven rules that the guide names as reporting less in rasp
- 864 in .svg files and 257 in .scss files, which the rules of rasp do not read
- 156 in files that rasp cannot parse, and names as such
- 124 by rules that rasp does not have, all named in the guide
- 112 in scripts of HTML pages, which `html = true` under `[lint.javascript]` turns on
- 27 in folders of other people's code, 354 for many small reasons

Reasons for what only rasp reports with an equal rule (3,319, with neutralised comments 3,389): 1,645 unused expressions such as `a && b()` and tests of types, 285 in dist and build folders, 212 by rules that Biome does not have on or as syntax errors, 44 in files that Biome cannot parse, the rest in small differences such as one finding for each unused import instead of one for all.

The five last commits changed 207 findings, all of them from "same" to "only Biome" because a comment for ESLint counts now. With neutralised comments no number changed.

### Speed and size

`scripts/bench.py count`, limit 3% for every command, final program:

- Against the base: between -0.4% and +1.1% (watch +1.1%, lint warm +1.0%, lint one +1.0%, lint cold +0.3%). Within the limit.
- Against the released 0.1.9: at most +2.5% (watch), lint one +2.3%, lint +1.4%, lint cold +1.2%; schema tables -18.5%, schema check -18.9%, run warm -9.2%. Within the limit.
- Bytes of the program: 199,898,568, which is +0.4% against the base (199,063,712) and +8.6% against 0.1.9 (184,022,760). Of the latter all but 0.4% was in the base already.
- `rasp lint` without cache, four cores, median of seven runs: hono 0.52 s with strict and 0.15 s without, cal.diy 5.0 s and 1.6 s. The guide says so.

## Still open

- yaml-and-markdown-rules-2 has a WORK-REPORT.md without a READY line, so none of its commits are in here.
- The times and counts are from a build without link-time optimisation, for both sides of each comparison. The released program is built with it.
- One test of the site needs WebKit, which cannot be downloaded here.
- A category set to `warn` or `error` turns on all rules of that category, as in oxlint, so next to `biome/use-template` also `prefer-template`, which reports the same place a second time.

## For the release notes

- `preset = "strict"` now also counts for `rasp lint`: the rules for JavaScript and TypeScript that Biome 2.6.4 has on by default are errors, and those for CSS and HTML are errors in `rasp check`. A project with strict will see new errors, also where Biome only warns. `[lint.javascript.rules]`, the categories, `extends`, overrides and comments for ESLint, oxlint and Biome all keep their say.
- A `preset` in the `rasp.toml` of a package counts for `rasp lint` in that package.
- Comments for Biome (`biome-ignore`) silence the rules that replace those of Biome.
- The rule `secrets` reads tracked files also behind .gitignore and in output folders, so a tracked bundle or source map can fail now. `[files] exclude` still leaves files out. Signed web tokens that are still valid, or that have no end and name a holder, are reported.
- `rasp config migrate` no longer drops `noConstantCondition` without a word.
- clippy leaves out a crate when `[files] exclude` covers all its files.
- A page with template tags that is no valid HTML is named in a warning and not checked.

READY 0a6a4ef74407ecea39cd0e23f6284093ef5ce27d
